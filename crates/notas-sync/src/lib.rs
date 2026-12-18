//! Notas sync: keeps a notes folder in a GitHub repository ("nube de conocimiento") by driving
//! the system `git` CLI (no libgit2). Every call is blocking; run it off the UI thread.
//!
//! Conflict policy: nothing is ever lost. When the same file changed on both sides, the local
//! version stays in place and the remote one is written beside it as
//! `<name> (conflicto YYYY-MM-DD HHmm).<ext>`.

mod error;
mod github;
mod history;
mod process;

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

pub use error::{classify, lang, set_lang, Error, ErrorKind, Result};
pub use github::{
    delete_github_token, forget_gh_cache, gh_available, gh_user, has_github_token,
    set_github_token, suggest_repo_name, token_user, valid_repo_name, RemoteRepo,
};

pub use history::{file_at, file_history, repo_root, Commit, HISTORY_LIMIT};
use process::{Git, CLONE, LOCAL, NETWORK};

/// Last commit of the repository.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LastCommit {
    /// Short hash.
    pub id: String,
    /// First line of the message.
    pub summary: String,
    /// Commit time (ms since the epoch).
    pub time_ms: i64,
}

/// What `status` sees in a folder (cheap: no network).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct SyncStatus {
    /// The folder is the root of a git repository.
    pub is_repo: bool,
    /// Repository root (= the folder when `is_repo`).
    pub root: Option<PathBuf>,
    /// Current branch (`None`: detached HEAD or not a repo).
    pub branch: Option<String>,
    /// URL of `origin`.
    pub remote_url: Option<String>,
    /// `https://github.com/owner/repo` when `origin` is on GitHub.
    pub web_url: Option<String>,
    /// Local commits not pushed yet.
    pub ahead: u32,
    /// Remote commits not merged yet (as of the last fetch).
    pub behind: u32,
    /// Changed / new / deleted files not committed yet.
    pub dirty_files: u32,
    /// Last commit.
    pub last_commit: Option<LastCommit>,
    /// Last successful sync by Notas (ms since the epoch), from our state file in `.git/`.
    pub last_sync: Option<i64>,
    /// The folder is inside another repository: its root.
    pub nested_in: Option<PathBuf>,
}

impl SyncStatus {
    /// Repository with an `origin` remote.
    pub fn connected(&self) -> bool {
        self.is_repo && self.remote_url.is_some()
    }
}

/// Result of a sync.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct SyncReport {
    /// Local changes were committed.
    pub committed: bool,
    /// Remote commits merged.
    pub pulled: u32,
    /// Commits were pushed.
    pub pushed: bool,
    /// Conflict copies written (paths relative to the folder, with `/`).
    pub conflicts: Vec<String>,
}

/// `.gitignore` written to new repositories (when the folder has none).
pub const GITIGNORE: &str = "# Notas: files that are not synced\n\
.obsidian/workspace*.json\n\
.obsidian/cache\n\
.trash/\n\
.DS_Store\n\
Thumbs.db\n\
desktop.ini\n\
*.tmp\n\
*.notas-tmp\n\
*.orig\n\
*.swp\n\
~$*\n";

const STATE_FILE: &str = "notas-sync.json";

// ---------------------------------------------------------------------------------------
// availability

/// `git` is installed.
pub fn git_available() -> bool {
    process::git_path()
        .is_some_and(|g| process::run(g, &["--version"], None, &[], LOCAL).is_ok_and(|o| o.ok))
}

/// Repositories of the account (most recently updated first), from `gh` or the token.
pub fn repo_list(limit: u32) -> Result<Vec<RemoteRepo>> {
    github::repo_list(limit)
}

// ---------------------------------------------------------------------------------------
// paths

/// Comparable form of a path: canonical, without `\\?\`, `/` separators, case-folded where the
/// file system usually is case-insensitive.
fn norm(p: &Path) -> String {
    let c = std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    let mut s = c.to_string_lossy().replace('\\', "/");
    if let Some(rest) = s.strip_prefix("//?/UNC/") {
        s = format!("//{rest}");
    } else if let Some(rest) = s.strip_prefix("//?/") {
        s = rest.to_string();
    }
    let s = s.trim_end_matches('/').to_string();
    if cfg!(any(windows, target_os = "macos")) {
        s.to_lowercase()
    } else {
        s
    }
}

/// Same folder (after canonicalization).
pub fn same_path(a: &Path, b: &Path) -> bool {
    norm(a) == norm(b)
}

/// `inner` is `outer` or below it.
pub fn path_within(inner: &Path, outer: &Path) -> bool {
    let (i, o) = (norm(inner), norm(outer));
    i == o || i.starts_with(&format!("{o}/"))
}

fn toplevel(git: &Git) -> Option<PathBuf> {
    git.get(&["rev-parse", "--show-toplevel"])
        .map(PathBuf::from)
}

/// First git repository found below `folder` (not `folder` itself), a few levels deep.
pub fn repo_below(folder: &Path) -> Option<PathBuf> {
    let mut stack = vec![(folder.to_path_buf(), 0u32)];
    let mut seen = 0u32;
    while let Some((dir, depth)) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in rd.flatten() {
            seen += 1;
            if seen > 50_000 {
                return None;
            }
            let Ok(ft) = e.file_type() else { continue };
            if !ft.is_dir() {
                continue;
            }
            let name = e.file_name();
            let name = name.to_string_lossy();
            if name == ".git" || name == "node_modules" || name == ".trash" {
                continue;
            }
            let p = e.path();
            if p.join(".git").exists() {
                return Some(p);
            }
            if depth < 6 && !name.starts_with('.') {
                stack.push((p, depth + 1));
            }
        }
    }
    None
}

/// Errors when `folder` is inside another repository or contains one.
fn check_nesting(git: &Git) -> Result<()> {
    if let Some(top) = toplevel(git) {
        if !same_path(&top, &git.dir) {
            return Err(Error::new(ErrorKind::Nested(top), ""));
        }
    }
    if let Some(below) = repo_below(&git.dir) {
        return Err(Error::new(ErrorKind::NestedBelow(below), ""));
    }
    Ok(())
}

fn check_folder(folder: &Path) -> Result<()> {
    if !folder.is_dir() {
        return Err(Error::new(
            ErrorKind::NotFolder,
            folder.display().to_string(),
        ));
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------
// one operation per folder at a time

static BUSY: Mutex<Option<HashSet<String>>> = Mutex::new(None);

struct FolderLock(String);

impl FolderLock {
    fn take(folder: &Path) -> Result<FolderLock> {
        let key = norm(folder);
        let mut g = BUSY.lock().unwrap_or_else(|e| e.into_inner());
        let set = g.get_or_insert_with(HashSet::new);
        if !set.insert(key.clone()) {
            return Err(Error::new(ErrorKind::Busy, key));
        }
        Ok(FolderLock(key))
    }
}

impl Drop for FolderLock {
    fn drop(&mut self) {
        let mut g = BUSY.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(set) = g.as_mut() {
            set.remove(&self.0);
        }
    }
}

/// A sync / create / connect of this folder is running.
pub fn is_busy(folder: &Path) -> bool {
    let key = norm(folder);
    BUSY.lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .is_some_and(|s| s.contains(&key))
}

// ---------------------------------------------------------------------------------------
// state file (.git/notas-sync.json)

#[derive(Debug, Default, Serialize, Deserialize)]
struct State {
    #[serde(default)]
    last_sync_ms: Option<i64>,
}

fn state_path(folder: &Path) -> Option<PathBuf> {
    let g = folder.join(".git");
    g.is_dir().then(|| g.join(STATE_FILE))
}

fn read_state(folder: &Path) -> State {
    state_path(folder)
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn write_state(folder: &Path, st: &State) {
    if let Some(p) = state_path(folder) {
        if let Ok(s) = serde_json::to_string_pretty(st) {
            if let Err(e) = std::fs::write(&p, s) {
                log::warn!("writing {}: {e}", p.display());
            }
        }
    }
}

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

// ---------------------------------------------------------------------------------------
// remotes

/// `https://github.com/owner/repo` for a GitHub remote URL (https, ssh or scp-like).
pub fn web_url(remote: &str) -> Option<String> {
    let r = remote.trim();
    let rest = r
        .strip_prefix("git@github.com:")
        .or_else(|| r.strip_prefix("ssh://git@github.com/"))
        .or_else(|| r.strip_prefix("https://github.com/"))
        .or_else(|| r.strip_prefix("http://github.com/"))
        .or_else(|| {
            // https://user@github.com/owner/repo
            let s = r.strip_prefix("https://")?;
            let (_, after) = s.split_once('@')?;
            after.strip_prefix("github.com/")
        })?;
    let rest = rest.trim_end_matches('/');
    let rest = rest.strip_suffix(".git").unwrap_or(rest);
    let mut parts = rest.split('/');
    let (owner, repo) = (parts.next()?, parts.next()?);
    if owner.is_empty() || repo.is_empty() || parts.next().is_some() {
        return None;
    }
    Some(format!("https://github.com/{owner}/{repo}"))
}

/// Accepts a clone URL (https, ssh, file), a local path or `owner/repo` (→ GitHub https URL).
pub fn normalize_remote(input: &str) -> Result<String> {
    let s = input.trim().trim_end_matches('/');
    let bad = || Error::new(ErrorKind::BadRemote, input.to_string());
    if s.is_empty() || (s.chars().any(char::is_whitespace) && !Path::new(s).is_dir()) {
        return Err(bad());
    }
    for p in ["https://", "http://", "ssh://", "git://", "file://", "git@"] {
        if s.starts_with(p) {
            return Ok(s.to_string());
        }
    }
    if let Some((owner, repo)) = s.split_once('/') {
        let ok = |x: &str| {
            !x.is_empty()
                && x.chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        };
        if ok(owner) && ok(repo) && !Path::new(s).is_absolute() {
            let repo = repo.strip_suffix(".git").unwrap_or(repo);
            return Ok(format!("https://github.com/{owner}/{repo}.git"));
        }
    }
    if Path::new(s).is_absolute() && Path::new(s).exists() {
        return Ok(s.to_string());
    }
    Err(bad())
}

/// Percent-encodes one URL path segment.
fn encode_segment(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// GitHub page of a file: `<web>/blob/<branch>/<rel>` (`rel` relative to the repo root, `/`).
pub fn file_web_url(web: &str, branch: &str, rel: &str) -> String {
    let path: Vec<String> = rel
        .split('/')
        .filter(|s| !s.is_empty())
        .map(encode_segment)
        .collect();
    format!(
        "{}/blob/{}/{}",
        web.trim_end_matches('/'),
        encode_segment(branch),
        path.join("/")
    )
}

// ---------------------------------------------------------------------------------------
// git helpers

fn has_remote(git: &Git) -> Option<String> {
    git.get(&["remote", "get-url", "origin"])
}

fn init_repo(git: &Git) -> Result<()> {
    if git.raw(&["init", "-q", "-b", "main"], LOCAL)?.ok {
        return Ok(());
    }
    // git < 2.28
    git.ok(&["init", "-q"])?;
    git.ok(&["symbolic-ref", "HEAD", "refs/heads/main"])?;
    Ok(())
}

/// Writes [`GITIGNORE`] when the folder has no `.gitignore`. Returns whether it wrote it.
pub fn ensure_gitignore(folder: &Path) -> Result<bool> {
    let p = folder.join(".gitignore");
    if p.exists() {
        return Ok(false);
    }
    std::fs::write(&p, GITIGNORE).map_err(|e| Error::new(ErrorKind::Other, e.to_string()))?;
    Ok(true)
}

/// Commit identity when git has none configured (fresh machines).
fn ensure_identity(git: &mut Git) {
    let has_email = git.get(&["config", "user.email"]).is_some();
    let has_name = git.get(&["config", "user.name"]).is_some();
    if has_email && has_name {
        return;
    }
    let login = gh_user();
    let name = login.clone().unwrap_or_else(|| "Notas".to_string());
    let email = login
        .map(|l| format!("{l}@users.noreply.github.com"))
        .unwrap_or_else(|| "notas@localhost".to_string());
    for k in ["GIT_AUTHOR_NAME", "GIT_COMMITTER_NAME"] {
        git.envs.push((k.into(), name.clone()));
    }
    for k in ["GIT_AUTHOR_EMAIL", "GIT_COMMITTER_EMAIL"] {
        git.envs.push((k.into(), email.clone()));
    }
}

fn is_unborn(git: &Git) -> bool {
    !git.raw(&["rev-parse", "-q", "--verify", "HEAD"], LOCAL)
        .is_ok_and(|o| o.ok)
}

fn current_branch(git: &Git) -> Result<String> {
    git.get(&["symbolic-ref", "--short", "-q", "HEAD"])
        .ok_or_else(|| Error::new(ErrorKind::Detached, ""))
}

fn operation_in_progress(git: &Git) -> bool {
    let Some(gd) = git.get(&["rev-parse", "--git-dir"]) else {
        return false;
    };
    let gd = git.dir.join(gd);
    [
        "MERGE_HEAD",
        "rebase-merge",
        "rebase-apply",
        "CHERRY_PICK_HEAD",
        "REVERT_HEAD",
    ]
    .iter()
    .any(|f| gd.join(f).exists())
}

fn ref_exists(git: &Git, r: &str) -> bool {
    git.raw(&["rev-parse", "-q", "--verify", r], LOCAL)
        .is_ok_and(|o| o.ok)
}

fn count(git: &Git, range: &str) -> u32 {
    git.get(&["rev-list", "--count", range])
        .and_then(|s| s.parse().ok())
        .unwrap_or(0)
}

fn stamp() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M").to_string()
}

fn sync_message() -> String {
    match lang() {
        notas_core::Lang::Es => format!("Notas: sincronización {}", stamp()),
        notas_core::Lang::En => format!("Notas: sync {}", stamp()),
    }
}

/// `git add -A` + commit when something changed. Returns whether it committed.
fn commit_all(git: &Git, msg: &str) -> Result<bool> {
    git.ok(&["add", "-A"])?;
    let staged = git.raw(&["diff", "--cached", "--quiet"], LOCAL)?;
    // Unborn HEAD: `diff --cached` compares with the empty tree, exit 1 = something staged.
    if staged.ok {
        return Ok(false);
    }
    git.ok(&["commit", "-q", "-m", msg])?;
    Ok(true)
}

/// Free name for the remote copy of a conflicted file, relative to the folder.
fn conflict_name(folder: &Path, rel: &str) -> String {
    let (dir, file) = match rel.rsplit_once('/') {
        Some((d, f)) => (format!("{d}/"), f.to_string()),
        None => (String::new(), rel.to_string()),
    };
    let fp = Path::new(&file);
    let stem = fp
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| file.clone());
    let ext = fp
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    let word = match lang() {
        notas_core::Lang::Es => "conflicto",
        notas_core::Lang::En => "conflict",
    };
    let when = chrono::Local::now().format("%Y-%m-%d %H%M").to_string();
    let mut n = 1;
    loop {
        let suffix = if n == 1 {
            String::new()
        } else {
            format!(" {n}")
        };
        let cand = format!("{dir}{stem} ({word} {when}{suffix}){ext}");
        if !folder.join(&cand).exists() {
            return cand;
        }
        n += 1;
    }
}

/// Unmerged paths and their stages (1 base, 2 ours, 3 theirs).
fn unmerged(git: &Git) -> Result<BTreeMap<String, Vec<u8>>> {
    let out = git.ok(&["ls-files", "-u", "-z"])?;
    let mut map: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    for rec in out.stdout.split(|b| *b == 0).filter(|r| !r.is_empty()) {
        let rec = String::from_utf8_lossy(rec);
        let Some((meta, path)) = rec.split_once('\t') else {
            continue;
        };
        let stage = meta
            .split_whitespace()
            .nth(2)
            .and_then(|s| s.parse::<u8>().ok())
            .unwrap_or(0);
        map.entry(path.to_string()).or_default().push(stage);
    }
    Ok(map)
}

/// Resolves every conflict keeping both versions (local in place, remote beside it) and
/// commits the merge. Returns the conflict copies.
fn resolve_keep_both(git: &Git) -> Result<Vec<String>> {
    let files = unmerged(git)?;
    let mut copies = Vec::new();
    for (path, stages) in &files {
        let (ours, theirs) = (stages.contains(&2), stages.contains(&3));
        let abs = git.dir.join(path);
        if theirs {
            let copy = conflict_name(&git.dir, path);
            git.ok(&["checkout", "--theirs", "--", path])?;
            std::fs::rename(&abs, git.dir.join(&copy))
                .map_err(|e| Error::new(ErrorKind::Other, format!("{path}: {e}")))?;
            if ours {
                git.ok(&["checkout", "--ours", "--", path])?;
                git.ok(&["add", "--", path])?;
            } else {
                // Deleted here, changed there: the remote version survives as the copy.
                git.ok(&["rm", "--cached", "-q", "--ignore-unmatch", "--", path])?;
            }
            git.ok(&["add", "--", &copy])?;
            copies.push(copy);
        } else if ours {
            // Changed here, deleted there: keep ours.
            git.ok(&["checkout", "--ours", "--", path])?;
            git.ok(&["add", "--", path])?;
        } else {
            git.ok(&["rm", "--cached", "-q", "--ignore-unmatch", "--", path])?;
        }
    }
    git.ok(&["commit", "-q", "--no-edit"])?;
    Ok(copies)
}

/// Merges `origin/<branch>`; conflicts are resolved with [`resolve_keep_both`].
fn merge_remote(git: &Git, branch: &str, unrelated: bool) -> Result<Vec<String>> {
    let target = format!("origin/{branch}");
    let mut args = vec!["merge", "--no-edit"];
    if unrelated {
        args.push("--allow-unrelated-histories");
    }
    args.push(&target);
    let out = git.raw(&args, LOCAL)?;
    if out.ok {
        return Ok(Vec::new());
    }
    if !unmerged(git)?.is_empty() {
        return resolve_keep_both(git);
    }
    // Failed before touching anything (e.g. an ignored file would be overwritten).
    let _ = git.raw(&["merge", "--abort"], LOCAL);
    Err(Error::new(error::classify(&out.stderr), out.stderr.trim()))
}

fn rejected(stderr: &str) -> bool {
    let s = stderr.to_ascii_lowercase();
    s.contains("[rejected]") || s.contains("fetch first") || s.contains("non-fast-forward")
}

/// Commit, fetch, merge (keep-both on conflicts), push. The repo root is `git.dir`.
fn sync_inner(git: &Git, unrelated: bool) -> Result<SyncReport> {
    if operation_in_progress(git) {
        return Err(Error::new(ErrorKind::InProgress, ""));
    }
    let branch = current_branch(git)?;
    has_remote(git).ok_or_else(|| Error::new(ErrorKind::NoRemote, ""))?;
    let mut report = SyncReport {
        committed: commit_all(git, &sync_message())?,
        ..Default::default()
    };
    git.check(&["fetch", "-q", "origin"], NETWORK)?;
    let remote_ref = format!("refs/remotes/origin/{branch}");
    for attempt in 0..3 {
        let on_remote = ref_exists(git, &remote_ref);
        if on_remote {
            let behind = if is_unborn(git) {
                count(git, &remote_ref)
            } else {
                count(git, &format!("HEAD..{remote_ref}"))
            };
            if behind > 0 {
                let copies = merge_remote(git, &branch, unrelated)?;
                report.pulled += behind;
                report.conflicts.extend(copies);
            }
        }
        let ahead = if is_unborn(git) {
            0
        } else if on_remote {
            count(git, &format!("{remote_ref}..HEAD"))
        } else {
            count(git, "HEAD")
        };
        if ahead == 0 {
            if on_remote {
                let _ = git.raw(
                    &[
                        "branch",
                        "-q",
                        &format!("--set-upstream-to=origin/{branch}"),
                    ],
                    LOCAL,
                );
            }
            break;
        }
        let refspec = format!("HEAD:refs/heads/{branch}");
        let out = git.raw(&["push", "-q", "origin", &refspec], NETWORK)?;
        if out.ok {
            report.pushed = true;
            let _ = git.raw(&["fetch", "-q", "origin", &branch], NETWORK);
            let _ = git.raw(
                &[
                    "branch",
                    "-q",
                    &format!("--set-upstream-to=origin/{branch}"),
                ],
                LOCAL,
            );
            break;
        }
        if rejected(&out.stderr) && attempt < 2 {
            // Someone pushed between our fetch and our push: merge again.
            git.check(&["fetch", "-q", "origin"], NETWORK)?;
            continue;
        }
        return Err(Error::new(error::classify(&out.stderr), out.stderr.trim()));
    }
    write_state(
        &git.dir,
        &State {
            last_sync_ms: Some(now_ms()),
        },
    );
    Ok(report)
}

/// A git runner for `folder` with identity and GitHub auth set up.
fn prepared(folder: &Path) -> Result<Git> {
    let mut git = Git::new(folder)?;
    ensure_identity(&mut git);
    git.envs.extend(github::auth_env());
    Ok(git)
}

// ---------------------------------------------------------------------------------------
// public operations

/// Status of `folder` (no network). Never fails: problems show as `is_repo: false`.
pub fn status(folder: &Path) -> SyncStatus {
    let mut st = SyncStatus::default();
    if !folder.is_dir() {
        return st;
    }
    let Ok(git) = Git::new(folder) else {
        return st;
    };
    match toplevel(&git) {
        None => return st,
        Some(top) if same_path(&top, folder) => {
            st.is_repo = true;
            st.root = Some(folder.to_path_buf());
        }
        Some(top) => {
            st.nested_in = Some(top);
            return st;
        }
    }
    st.last_sync = read_state(folder).last_sync_ms;
    st.branch = git.get(&["symbolic-ref", "--short", "-q", "HEAD"]);
    st.remote_url = has_remote(&git);
    st.web_url = st.remote_url.as_deref().and_then(web_url);
    let upstream = st
        .branch
        .as_ref()
        .map(|b| format!("refs/remotes/origin/{b}"))
        .filter(|r| ref_exists(&git, r));
    if let (Some(up), false) = (&upstream, is_unborn(&git)) {
        if let Some(s) = git.get(&[
            "rev-list",
            "--left-right",
            "--count",
            &format!("HEAD...{up}"),
        ]) {
            let mut it = s.split_whitespace().filter_map(|n| n.parse::<u32>().ok());
            st.ahead = it.next().unwrap_or(0);
            st.behind = it.next().unwrap_or(0);
        }
    } else if !is_unborn(&git) {
        st.ahead = count(&git, "HEAD");
    }
    if let Ok(o) = git.raw(
        &[
            "status",
            "--porcelain",
            "-z",
            "--no-renames",
            "--untracked-files=all",
        ],
        LOCAL,
    ) {
        if o.ok {
            st.dirty_files = o
                .stdout
                .split(|b| *b == 0)
                .filter(|r| !r.is_empty())
                .count() as u32;
        }
    }
    if let Some(s) = git.get(&["log", "-1", "--format=%h%x00%s%x00%ct"]) {
        let mut p = s.split('\0');
        if let (Some(id), Some(sum), Some(t)) = (p.next(), p.next(), p.next()) {
            st.last_commit = Some(LastCommit {
                id: id.to_string(),
                summary: sum.to_string(),
                time_ms: t.trim().parse::<i64>().unwrap_or(0) * 1000,
            });
        }
    }
    st
}

/// Creates a new GitHub repository for `folder` and pushes it. Returns its web URL.
///
/// Uses `gh repo create --source … --remote origin --push` when the GitHub CLI is logged in,
/// else the REST API with the token from the keyring; neither → [`ErrorKind::GhMissing`].
pub fn create_github_repo(
    folder: &Path,
    name: &str,
    private: bool,
    description: &str,
) -> Result<String> {
    check_folder(folder)?;
    let _lock = FolderLock::take(folder)?;
    let name = name.trim();
    if !valid_repo_name(name) {
        return Err(Error::new(ErrorKind::BadName, name.to_string()));
    }
    let use_gh = gh_available();
    if !use_gh && !has_github_token() {
        return Err(Error::new(ErrorKind::GhMissing, ""));
    }
    let mut git = Git::new(folder)?;
    check_nesting(&git)?;
    let fresh = toplevel(&git).is_none();
    if fresh {
        init_repo(&git)?;
    }
    if let Some(url) = has_remote(&git) {
        return Err(Error::new(ErrorKind::RemoteExists(url), ""));
    }
    ensure_identity(&mut git);
    ensure_gitignore(folder)?;
    let first = match lang() {
        notas_core::Lang::Es => "Notas: primera versión",
        notas_core::Lang::En => "Notas: first version",
    };
    commit_all(&git, first)?;
    if is_unborn(&git) {
        git.ok(&["commit", "-q", "--allow-empty", "-m", first])?;
    }
    let branch = current_branch(&git)?;
    let web = if use_gh {
        let printed = github::create_with_gh(folder, name, private, description)?;
        printed
            .or_else(|| has_remote(&git).as_deref().and_then(web_url))
            .unwrap_or_default()
    } else {
        let created = github::create_with_token(name, private, description)?;
        git.ok(&["remote", "add", "origin", &created.clone])?;
        git.envs.extend(github::auth_env());
        git.check(
            &[
                "push",
                "-q",
                "-u",
                "origin",
                &format!("HEAD:refs/heads/{branch}"),
            ],
            NETWORK,
        )?;
        created.web
    };
    let _ = git.raw(&["fetch", "-q", "origin"], NETWORK);
    let _ = git.raw(
        &[
            "branch",
            "-q",
            &format!("--set-upstream-to=origin/{branch}"),
        ],
        LOCAL,
    );
    write_state(
        folder,
        &State {
            last_sync_ms: Some(now_ms()),
        },
    );
    Ok(web)
}

/// Remote's default branch (`ls-remote --symref`), else `main` / `master` when fetched.
fn remote_default_branch(git: &Git) -> Option<String> {
    if let Ok(o) = git.raw(&["ls-remote", "--symref", "origin", "HEAD"], NETWORK) {
        if o.ok {
            let text = String::from_utf8_lossy(&o.stdout).into_owned();
            for line in text.lines() {
                if let Some(rest) = line.strip_prefix("ref: refs/heads/") {
                    if let Some((b, _)) = rest.split_once('\t') {
                        return Some(b.to_string());
                    }
                }
            }
        }
    }
    ["main", "master"]
        .into_iter()
        .find(|b| ref_exists(git, &format!("refs/remotes/origin/{b}")))
        .map(str::to_string)
}

/// Connects `folder` to an existing repository (URL, path or `owner/repo`): init if needed,
/// set `origin`, fetch, merge the remote history with the local files (keep-both on
/// conflicts), push, set the upstream.
pub fn connect(folder: &Path, remote: &str) -> Result<SyncReport> {
    check_folder(folder)?;
    let _lock = FolderLock::take(folder)?;
    let url = normalize_remote(remote)?;
    let mut git = Git::new(folder)?;
    check_nesting(&git)?;
    let fresh = toplevel(&git).is_none();
    if fresh {
        init_repo(&git)?;
    }
    let res = (|| {
        if operation_in_progress(&git) {
            return Err(Error::new(ErrorKind::InProgress, ""));
        }
        ensure_identity(&mut git);
        git.envs.extend(github::auth_env());
        if has_remote(&git).is_some() {
            git.ok(&["remote", "set-url", "origin", &url])?;
        } else {
            git.ok(&["remote", "add", "origin", &url])?;
        }
        git.check(&["fetch", "-q", "origin"], NETWORK)?;
        let remote_head = remote_default_branch(&git);
        let remote_has_ignore = remote_head.as_ref().is_some_and(|b| {
            git.raw(
                &["cat-file", "-e", &format!("origin/{b}:.gitignore")],
                LOCAL,
            )
            .is_ok_and(|o| o.ok)
        });
        if !remote_has_ignore {
            ensure_gitignore(folder)?;
        }
        let first = match lang() {
            notas_core::Lang::Es => "Notas: primera sincronización",
            notas_core::Lang::En => "Notas: first sync",
        };
        let first_commit = commit_all(&git, first)?;
        let branch = current_branch(&git)?;
        if let Some(r) = &remote_head {
            let has_upstream = git
                .get(&["rev-parse", "--abbrev-ref", "--symbolic-full-name", "@{u}"])
                .is_some();
            if *r != branch
                && !ref_exists(&git, &format!("refs/remotes/origin/{branch}"))
                && !has_upstream
            {
                if is_unborn(&git) {
                    git.ok(&["symbolic-ref", "HEAD", &format!("refs/heads/{r}")])?;
                } else {
                    git.ok(&["branch", "-M", r])?;
                }
            }
        }
        let mut rep = sync_inner(&git, true)?;
        rep.committed |= first_commit;
        Ok(rep)
    })();
    if res.is_err() && fresh {
        // Leave the folder as it was.
        let _ = remove_git_dir(folder);
    }
    res
}

/// Commits, pulls (merge; keep-both on conflicts) and pushes `folder`, which must be the root
/// of a repository with an `origin` remote.
pub fn sync(folder: &Path) -> Result<SyncReport> {
    check_folder(folder)?;
    let _lock = FolderLock::take(folder)?;
    let git = Git::new(folder)?;
    match toplevel(&git) {
        None => return Err(Error::new(ErrorKind::NotRepo, "")),
        Some(top) if !same_path(&top, folder) => {
            return Err(Error::new(ErrorKind::Nested(top), ""))
        }
        Some(_) => {}
    }
    let git = prepared(folder)?;
    sync_inner(&git, false)
}

/// Clears the read-only bit of every file below `p` (git marks object files read-only;
/// Windows refuses to delete those).
fn make_writable(p: &Path) {
    if let Ok(rd) = std::fs::read_dir(p) {
        for e in rd.flatten() {
            let path = e.path();
            if let Ok(m) = e.metadata() {
                if m.is_dir() {
                    make_writable(&path);
                } else {
                    let mut perm = m.permissions();
                    #[allow(clippy::permissions_set_readonly_false)]
                    perm.set_readonly(false);
                    let _ = std::fs::set_permissions(&path, perm);
                }
            }
        }
    }
}

fn remove_git_dir(folder: &Path) -> std::io::Result<()> {
    let g = folder.join(".git");
    if !g.is_dir() {
        return Ok(());
    }
    make_writable(&g);
    std::fs::remove_dir_all(&g)
}

// ---------------------------------------------------------------------------------------
// clone

/// What a running clone is doing (parsed from git's progress output).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClonePhase {
    /// Connecting / the server is counting and compressing objects.
    Preparing,
    /// Downloading objects.
    Receiving,
    /// Resolving deltas.
    Resolving,
    /// Writing the files of the working tree.
    CheckingOut,
}

/// Cancel flag and live progress of [`clone_repo_with`] (share it with an `Arc`).
#[derive(Debug, Default)]
pub struct CloneControl {
    cancel: AtomicBool,
    line: Mutex<String>,
}

impl CloneControl {
    /// New control (not cancelled, no progress yet).
    pub fn new() -> CloneControl {
        CloneControl::default()
    }

    /// Asks the clone to stop; it rolls back and returns [`ErrorKind::Cancelled`].
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    /// Cancel was asked.
    pub fn is_cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }

    /// Current phase and percentage (0–100), once git reports some.
    pub fn progress(&self) -> Option<(ClonePhase, u8)> {
        parse_progress(&self.line.lock().unwrap_or_else(|e| e.into_inner()))
    }
}

/// `Receiving objects:  45% (450/1000), 1.2 MiB | 2 MiB/s` → `(Receiving, 45)`.
pub fn parse_progress(line: &str) -> Option<(ClonePhase, u8)> {
    let l = line.trim().trim_start_matches("remote:").trim();
    let (what, rest) = l.split_once(':')?;
    let what = what.to_ascii_lowercase();
    let phase = if what.starts_with("receiving") {
        ClonePhase::Receiving
    } else if what.starts_with("resolving") {
        ClonePhase::Resolving
    } else if what.starts_with("updating files") || what.starts_with("checking out") {
        ClonePhase::CheckingOut
    } else if what.starts_with("counting")
        || what.starts_with("compressing")
        || what.starts_with("enumerating")
        || what.starts_with("total")
    {
        ClonePhase::Preparing
    } else {
        return None;
    };
    let pct = rest
        .split_whitespace()
        .find_map(|w| w.strip_suffix('%'))
        .and_then(|n| n.parse::<u8>().ok())
        .unwrap_or(0)
        .min(100);
    Some((phase, pct))
}

/// Name for the clone's folder from a remote (`owner/repo`, URL or path): the repository name
/// without `.git`.
pub fn repo_folder_name(remote: &str) -> String {
    let s = remote.trim().trim_end_matches(['/', '\\']);
    let last = s.rsplit(['/', '\\', ':']).next().unwrap_or("");
    last.strip_suffix(".git").unwrap_or(last).to_string()
}

/// Valid single folder name on every OS we support.
pub fn valid_folder_name(name: &str) -> bool {
    let n = name.trim();
    !n.is_empty()
        && n != "."
        && n != ".."
        && n.len() <= 200
        && !n.ends_with('.')
        && !n.chars().any(|c| {
            c.is_control() || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
        })
}

/// Clones `remote` (URL, path or `owner/repo`) into `parent/folder_name`; see
/// [`clone_repo_with`].
pub fn clone_repo(remote: &str, parent: &Path, folder_name: &str) -> Result<PathBuf> {
    clone_repo_with(remote, parent, folder_name, &CloneControl::new())
}

/// Clones `remote` into `parent/folder_name` and returns that folder. The folder may exist only
/// if it is empty ([`ErrorKind::TargetNotEmpty`] otherwise); `parent` must exist and not be
/// inside another repository. GitHub auth as for sync; timeout 30 min; `ctl` can cancel it
/// and shows progress. On any failure the folder is removed (or emptied, if it existed).
pub fn clone_repo_with(
    remote: &str,
    parent: &Path,
    folder_name: &str,
    ctl: &CloneControl,
) -> Result<PathBuf> {
    let url = normalize_remote(remote)?;
    let name = folder_name.trim();
    if !valid_folder_name(name) {
        return Err(Error::new(ErrorKind::BadFolderName, name.to_string()));
    }
    check_folder(parent)?;
    let target = parent.join(name);
    let existed = target.exists();
    if existed {
        let empty =
            target.is_dir() && std::fs::read_dir(&target).is_ok_and(|mut rd| rd.next().is_none());
        if !empty {
            return Err(Error::new(ErrorKind::TargetNotEmpty(target.clone()), ""));
        }
    }
    let git = Git::new(parent)?;
    if let Some(top) = toplevel(&git) {
        return Err(Error::new(ErrorKind::Nested(top), ""));
    }
    let _lock = FolderLock::take(&target)?;
    let exe = process::git_path().ok_or_else(|| Error::new(ErrorKind::GitMissing, ""))?;
    let target_s = target.to_string_lossy().into_owned();
    let envs = github::auth_env();
    let res = process::run_live(
        exe,
        &[
            "-c",
            "core.longpaths=true",
            "clone",
            "--progress",
            "--",
            &url,
            &target_s,
        ],
        Some(parent),
        &envs,
        CLONE,
        Some(process::Live {
            cancel: &ctl.cancel,
            progress: &ctl.line,
        }),
    )
    .and_then(|out| {
        if out.ok {
            Ok(())
        } else {
            log::warn!("git clone failed: {}", out.stderr.trim());
            Err(Error::new(error::classify(&out.stderr), out.stderr.trim()))
        }
    });
    if let Err(e) = res {
        rollback_clone(&target, existed);
        return Err(e);
    }
    write_state(
        &target,
        &State {
            last_sync_ms: Some(now_ms()),
        },
    );
    Ok(target)
}

/// Removes what a failed clone left: the folder, or only its content when it existed before.
fn rollback_clone(target: &Path, existed: bool) {
    if !target.exists() {
        return;
    }
    make_writable(target);
    let r = if existed {
        std::fs::read_dir(target).map(|rd| {
            for e in rd.flatten() {
                let p = e.path();
                let _ = if p.is_dir() {
                    std::fs::remove_dir_all(&p)
                } else {
                    std::fs::remove_file(&p)
                };
            }
        })
    } else {
        std::fs::remove_dir_all(target)
    };
    if let Err(e) = r {
        log::warn!("clone rollback {}: {e}", target.display());
    }
}

/// Forgets Notas' sync state for `folder`. The repository (`.git/`) stays unless `remove_git`.
pub fn disconnect(folder: &Path, remove_git: bool) -> Result<()> {
    let _lock = FolderLock::take(folder)?;
    if let Some(p) = state_path(folder) {
        let _ = std::fs::remove_file(p);
    }
    if remove_git {
        remove_git_dir(folder).map_err(|e| Error::new(ErrorKind::Other, e.to_string()))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
