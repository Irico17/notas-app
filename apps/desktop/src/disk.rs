//! What the open note looked like on disk when it was loaded or last written, to notice
//! edits made by other programs (Obsidian, sync tools) before autosave overwrites them.

use std::hash::{Hash, Hasher};
use std::time::SystemTime;

use notas_core::Vault;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiskStamp {
    pub path: String,
    pub len: u64,
    pub mtime: Option<SystemTime>,
    pub hash: u64,
}

pub fn hash(bytes: &[u8]) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    bytes.hash(&mut h);
    h.finish()
}

/// Stamp of `rel` as it is on disk now, with its text. `None` if it cannot be read.
pub fn read(vault: &Vault, rel: &str) -> Option<(DiskStamp, String)> {
    let p = vault.resolve(rel).ok()?;
    let bytes = std::fs::read(&p).ok()?;
    let meta = std::fs::metadata(&p).ok()?;
    let stamp = DiskStamp {
        path: rel.to_string(),
        len: meta.len(),
        mtime: meta.modified().ok(),
        hash: hash(&bytes),
    };
    Some((stamp, String::from_utf8_lossy(&bytes).into_owned()))
}

/// Result of comparing the disk with a stamp.
#[derive(Debug)]
pub enum Check {
    /// Unchanged (possibly with a refreshed stamp: touched but same bytes).
    Same(DiskStamp),
    /// Other content on disk now.
    Changed(DiskStamp, String),
    /// The file is gone (deleted, renamed or moved by another program).
    Missing,
}

pub fn check(vault: &Vault, known: &DiskStamp) -> Check {
    let Ok(p) = vault.resolve(&known.path) else {
        return Check::Missing;
    };
    let Ok(meta) = std::fs::metadata(&p) else {
        return Check::Missing;
    };
    if meta.len() == known.len && meta.modified().ok() == known.mtime {
        return Check::Same(known.clone());
    }
    match read(vault, &known.path) {
        Some((st, _)) if st.hash == known.hash => Check::Same(st),
        Some((st, text)) => Check::Changed(st, text),
        None => Check::Missing,
    }
}

/// Writes `text` only if the disk still matches `known` (or `force`). Returns the new stamp,
/// or the disk state that blocked the write.
pub fn write_checked(
    vault: &Vault,
    known: Option<&DiskStamp>,
    rel: &str,
    text: &str,
    force: bool,
) -> Result<Result<DiskStamp, Check>, String> {
    if !force {
        if let Some(k) = known.filter(|k| k.path == rel) {
            match check(vault, k) {
                Check::Same(_) => {}
                Check::Changed(st, disk) if disk == text => return Ok(Ok(st)),
                other => return Ok(Err(other)),
            }
        }
    }
    vault.write(rel, text).map_err(|e| e.to_string())?;
    let p = vault.resolve(rel).map_err(|e| e.to_string())?;
    let meta = std::fs::metadata(&p).map_err(|e| e.to_string())?;
    Ok(Ok(DiskStamp {
        path: rel.to_string(),
        len: meta.len(),
        mtime: meta.modified().ok(),
        hash: hash(text.as_bytes()),
    }))
}

/// A free sibling name for a copy that could not be saved over a changed file:
/// `Nota (conflicto).md`, `Nota (conflicto 2).md`...
pub fn conflict_copy_rel(vault: &Vault, rel: &str, word: &str) -> String {
    let (parent, name) = rel.rsplit_once('/').unwrap_or(("", rel));
    let stem = name.strip_suffix(".md").unwrap_or(name);
    (1..1000)
        .map(|n| {
            let suffix = if n == 1 {
                format!("({word})")
            } else {
                format!("({word} {n})")
            };
            notas_core::paths::join_rel(parent, &format!("{stem} {suffix}.md"))
        })
        .find(|r| vault.resolve(r).is_ok_and(|p| !p.exists()))
        .unwrap_or_else(|| format!("{stem} ({word}).md"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_external_edits() {
        let dir = std::env::temp_dir().join(format!("notas-disk-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let v = Vault::open(&dir, notas_core::Lang::Es).unwrap();
        v.write("n.md", "uno").unwrap();
        let (st, text) = read(&v, "n.md").unwrap();
        assert_eq!(text, "uno");
        assert!(matches!(check(&v, &st), Check::Same(_)));
        // Our own checked write updates the stamp.
        let st = write_checked(&v, Some(&st), "n.md", "dos", false)
            .unwrap()
            .unwrap();
        assert!(matches!(check(&v, &st), Check::Same(_)));
        // Someone else writes: blocked, then forced.
        std::fs::write(dir.join("n.md"), "de obsidian").unwrap();
        match write_checked(&v, Some(&st), "n.md", "tres", false).unwrap() {
            Err(Check::Changed(_, t)) => assert_eq!(t, "de obsidian"),
            other => panic!("{other:?}"),
        }
        let st = write_checked(&v, Some(&st), "n.md", "tres", true)
            .unwrap()
            .unwrap();
        assert_eq!(v.read("n.md").unwrap(), "tres");
        std::fs::remove_file(dir.join("n.md")).unwrap();
        assert!(matches!(check(&v, &st), Check::Missing));
        assert_eq!(
            conflict_copy_rel(&v, "a/n.md", "conflicto"),
            "a/n (conflicto).md"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
