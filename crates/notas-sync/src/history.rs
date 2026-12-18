//! Version history of one file (read-only: never rewrites anything in the repository).

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{Error, ErrorKind, Result};
use crate::process::{Git, LOCAL};

/// Most commits listed by [`file_history`].
pub const HISTORY_LIMIT: u32 = 300;

/// A commit that touched a file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Commit {
    /// Full hash (pass it to [`file_at`]).
    pub id: String,
    /// Short hash.
    pub short: String,
    /// Author name.
    pub author: String,
    /// Commit time (ms since the epoch).
    pub time_ms: i64,
    /// First line of the message.
    pub summary: String,
    /// The file's path in that commit, relative to the repository root with `/` (differs from
    /// today's path when the file was renamed later).
    pub path: String,
}

/// Root of the repository holding `path` (a file or folder), if any.
pub fn repo_root(path: &Path) -> Option<PathBuf> {
    let dir = if path.is_dir() {
        path.to_path_buf()
    } else {
        path.parent()?.to_path_buf()
    };
    if !dir.is_dir() {
        return None;
    }
    let git = Git::new(&dir).ok()?;
    git.get(&["rev-parse", "--show-toplevel"])
        .map(PathBuf::from)
}

fn check_rel(rel: &str) -> Result<String> {
    let rel = rel.replace('\\', "/");
    let bad = rel.trim().is_empty()
        || rel.starts_with('/')
        || rel.starts_with('-')
        || rel.contains(':')
        || rel.split('/').any(|s| s == "..");
    if bad {
        return Err(Error::new(ErrorKind::Other, format!("bad path: {rel}")));
    }
    Ok(rel)
}

/// Commits touching `rel` (relative to `folder`, following renames), newest first, at most
/// [`HISTORY_LIMIT`]. Empty when the file was never committed. Local only, no network.
pub fn file_history(folder: &Path, rel: &str) -> Result<Vec<Commit>> {
    let rel = check_rel(rel)?;
    let git = Git::new(folder)?;
    let limit = format!("-n{HISTORY_LIMIT}");
    // GIT_LITERAL_PATHSPECS=1 is set for every git process: `rel` is matched literally.
    let out = git.raw(
        &[
            "-c",
            "log.showSignature=false",
            "log",
            "--follow",
            "--no-color",
            &limit,
            "--format=%x1e%H%x1f%h%x1f%an%x1f%ct%x1f%s",
            "--name-only",
            "-z",
            "--",
            &rel,
        ],
        LOCAL,
    )?;
    if !out.ok {
        // A repository without commits yet has no history.
        if out.stderr.contains("does not have any commits")
            || out.stderr.contains("bad default revision")
        {
            return Ok(Vec::new());
        }
        return Err(Error::new(crate::classify(&out.stderr), out.stderr.trim()));
    }
    Ok(parse_log(&String::from_utf8_lossy(&out.stdout), &rel))
}

/// Parses `git log --format=%x1e%H%x1f%h%x1f%an%x1f%ct%x1f%s --name-only -z`.
fn parse_log(text: &str, current: &str) -> Vec<Commit> {
    let mut last_path = current.to_string();
    let mut out = Vec::new();
    for rec in text.split('\u{1e}').filter(|r| !r.trim().is_empty()) {
        let (head, rest) = rec.split_once('\0').unwrap_or((rec, ""));
        let f: Vec<&str> = head.split('\u{1f}').collect();
        if f.len() < 5 {
            continue;
        }
        let path = rest
            .split('\0')
            .map(|s| s.trim_matches('\n'))
            .find(|s| !s.is_empty())
            .map(str::to_string);
        if let Some(p) = &path {
            last_path = p.clone();
        }
        out.push(Commit {
            id: f[0].trim().to_string(),
            short: f[1].to_string(),
            author: f[2].to_string(),
            time_ms: f[3].trim().parse::<i64>().unwrap_or(0) * 1000,
            summary: f[4].trim_end().to_string(),
            path: path.unwrap_or_else(|| last_path.clone()),
        });
    }
    out
}

/// Contents of `path` (relative to the repository root, as in [`Commit::path`]) at commit
/// `rev`. Not UTF-8 bytes are replaced. Local only.
pub fn file_at(folder: &Path, rev: &str, path: &str) -> Result<String> {
    let path = check_rel(path)?;
    let ok_rev = !rev.is_empty() && rev.len() <= 64 && rev.chars().all(|c| c.is_ascii_hexdigit());
    if !ok_rev {
        return Err(Error::new(ErrorKind::Other, format!("bad revision: {rev}")));
    }
    let git = Git::new(folder)?;
    let spec = format!("{rev}:{path}");
    let out = git.check(&["cat-file", "blob", &spec], LOCAL)?;
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_log_records() {
        let text = "\u{1e}aaa\u{1f}a\u{1f}Ana\u{1f}1700000000\u{1f}cuatro\0\nc d.md\0\
                    \u{1e}bbb\u{1f}b\u{1f}Ana\u{1f}1690000000\u{1f}merge\0\
                    \u{1e}ccc\u{1f}c\u{1f}Bo\u{1f}1680000000\u{1f}uno\0\na b.md\0";
        let c = parse_log(text, "c d.md");
        assert_eq!(c.len(), 3);
        assert_eq!(c[0].path, "c d.md");
        assert_eq!(c[0].time_ms, 1_700_000_000_000);
        assert_eq!(c[1].path, "c d.md");
        assert_eq!(c[1].summary, "merge");
        assert_eq!(c[2].path, "a b.md");
        assert_eq!(c[2].author, "Bo");
    }

    #[test]
    fn rejects_odd_input() {
        assert!(check_rel("../x.md").is_err());
        assert!(check_rel("C:/x.md").is_err());
        assert!(check_rel("--output=x").is_err());
        assert!(check_rel("a/b.md").is_ok());
        assert!(file_at(Path::new("."), "HEAD~1", "a.md").is_err());
        assert!(file_at(Path::new("."), "abc;rm", "a.md").is_err());
    }
}
