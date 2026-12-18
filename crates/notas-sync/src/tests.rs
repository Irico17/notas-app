//! End-to-end tests against local bare repositories (no network, no GitHub).

use std::path::{Path, PathBuf};
use std::sync::Once;

use super::*;

/// Hermetic git config for every test process (identity, no user hooks/aliases).
fn setup() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let dir = std::env::temp_dir().join(format!("notas-sync-test-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let cfg = dir.join("gitconfig");
        let _ = std::fs::write(
            &cfg,
            "[user]\n\tname = Notas Test\n\temail = test@example.com\n[init]\n\tdefaultBranch = main\n",
        );
        std::env::set_var("GIT_CONFIG_GLOBAL", &cfg);
    });
}

fn tmp() -> tempfile::TempDir {
    setup();
    tempfile::tempdir().expect("tempdir")
}

/// Runs git in `dir` (test-side operations, like a second machine).
fn git(dir: &Path, args: &[&str]) -> String {
    let exe = process::git_path().expect("git is needed for these tests");
    let out = process::run(exe, args, Some(dir), &[], LOCAL).expect("git runs");
    assert!(
        out.ok,
        "git {} failed in {}: {}",
        args.join(" "),
        dir.display(),
        out.stderr
    );
    out.text()
}

fn write(p: &Path, text: &str) {
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d).unwrap();
    }
    std::fs::write(p, text).unwrap();
}

fn read(p: &Path) -> String {
    std::fs::read_to_string(p)
        .unwrap_or_else(|e| panic!("{}: {e}", p.display()))
        .replace("\r\n", "\n")
}

/// A bare "remote" in `root/remote.git`.
fn bare(root: &Path) -> PathBuf {
    let b = root.join("remote.git");
    std::fs::create_dir_all(&b).unwrap();
    git(&b, &["init", "-q", "--bare", "-b", "main"]);
    b
}

fn file_url(p: &Path) -> String {
    let s = p.to_string_lossy().replace('\\', "/");
    if s.starts_with('/') {
        format!("file://{s}")
    } else {
        format!("file:///{s}")
    }
}

/// A clone of `remote` in `root/name` (the "other machine").
fn clone(root: &Path, remote: &Path, name: &str) -> PathBuf {
    git(root, &["clone", "-q", &file_url(remote), name]);
    root.join(name)
}

fn push_from(dir: &Path, msg: &str) {
    git(dir, &["add", "-A"]);
    git(dir, &["commit", "-q", "-m", msg]);
    git(dir, &["push", "-q", "origin", "HEAD"]);
}

/// Files tracked on the bare remote's `main`.
fn remote_files(remote: &Path) -> Vec<String> {
    git(remote, &["ls-tree", "-r", "--name-only", "main"])
        .lines()
        .map(str::to_string)
        .collect()
}

fn remote_file(remote: &Path, path: &str) -> String {
    let exe = process::git_path().unwrap();
    let out = process::run(
        exe,
        &["show", &format!("main:{path}")],
        Some(remote),
        &[],
        LOCAL,
    )
    .unwrap();
    assert!(out.ok, "{}", out.stderr);
    String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n")
}

fn conflict_copies(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.contains("(confl"))
        .collect();
    v.sort();
    v
}

#[test]
fn connect_folder_with_notes_to_empty_remote() {
    let t = tmp();
    let remote = bare(t.path());
    let notes = t.path().join("Notas");
    write(&notes.join("idea.md"), "# Idea\n");
    write(&notes.join("Proyectos/plan.md"), "plan\n");
    write(&notes.join(".trash/old.md"), "old\n");

    let rep = connect(&notes, &file_url(&remote)).unwrap();
    assert!(rep.pushed && rep.committed && rep.conflicts.is_empty());

    let files = remote_files(&remote);
    assert!(files.contains(&"idea.md".to_string()));
    assert!(files.contains(&"Proyectos/plan.md".to_string()));
    assert!(files.contains(&".gitignore".to_string()), "{files:?}");
    assert!(!files.iter().any(|f| f.starts_with(".trash")), "{files:?}");
    assert_eq!(read(&notes.join(".gitignore")), GITIGNORE);

    let st = status(&notes);
    assert!(st.is_repo && st.connected());
    assert_eq!(st.branch.as_deref(), Some("main"));
    assert_eq!((st.ahead, st.behind, st.dirty_files), (0, 0, 0));
    assert!(st.last_sync.is_some() && st.last_commit.is_some());
    assert!(st.web_url.is_none(), "file remotes have no web page");
}

#[test]
fn connect_empty_folder_to_remote_with_history() {
    let t = tmp();
    let remote = bare(t.path());
    let other = clone(t.path(), &remote, "other");
    write(&other.join("a.md"), "desde otra máquina\n");
    write(&other.join(".gitignore"), "*.bak\n");
    push_from(&other, "seed");

    let notes = t.path().join("vacía");
    std::fs::create_dir_all(&notes).unwrap();
    // A local path works as well as a URL.
    let rep = connect(&notes, &remote.to_string_lossy()).unwrap();
    assert_eq!(rep.pulled, 1);
    assert!(rep.conflicts.is_empty());
    assert_eq!(read(&notes.join("a.md")), "desde otra máquina\n");
    // The remote's .gitignore is kept, ours is not added.
    assert_eq!(read(&notes.join(".gitignore")), "*.bak\n");
    assert_eq!(status(&notes).ahead, 0);
}

#[test]
fn connect_merges_unrelated_histories_keeping_both() {
    let t = tmp();
    let remote = bare(t.path());
    let other = clone(t.path(), &remote, "other");
    write(&other.join("README.md"), "remoto\n");
    write(&other.join("solo-remoto.md"), "r\n");
    push_from(&other, "seed");

    let notes = t.path().join("notes");
    write(&notes.join("README.md"), "local\n");
    write(&notes.join("solo-local.md"), "l\n");
    let rep = connect(&notes, &file_url(&remote)).unwrap();
    assert_eq!(rep.conflicts.len(), 1, "{rep:?}");
    assert_eq!(read(&notes.join("README.md")), "local\n");
    assert_eq!(read(&notes.join(&rep.conflicts[0])), "remoto\n");
    assert!(notes.join("solo-remoto.md").exists() && notes.join("solo-local.md").exists());
    let files = remote_files(&remote);
    for f in [
        "README.md",
        "solo-local.md",
        "solo-remoto.md",
        &rep.conflicts[0],
    ] {
        assert!(files.contains(&f.to_string()), "{f} missing in {files:?}");
    }
}

#[test]
fn sync_both_directions() {
    let t = tmp();
    let remote = bare(t.path());
    let a = t.path().join("a");
    write(&a.join("uno.md"), "1\n");
    connect(&a, &file_url(&remote)).unwrap();
    let b = clone(t.path(), &remote, "b");

    // Nothing to do.
    let rep = sync(&a).unwrap();
    assert_eq!(rep, SyncReport::default());

    // Remote change + local change in another file.
    write(&b.join("dos.md"), "2\n");
    push_from(&b, "from b");
    write(&a.join("uno.md"), "1 editado\n");
    write(&a.join("Canción ñ.md"), "ñ\n");
    let rep = sync(&a).unwrap();
    assert!(rep.committed && rep.pushed, "{rep:?}");
    assert_eq!(rep.pulled, 1);
    assert!(rep.conflicts.is_empty());
    assert_eq!(read(&a.join("dos.md")), "2\n");
    assert_eq!(remote_file(&remote, "uno.md"), "1 editado\n");
    assert_eq!(remote_file(&remote, "Canción ñ.md"), "ñ\n");
    let msg = git(&remote, &["log", "-1", "--format=%s", "main"]);
    assert!(
        msg.starts_with("Merge") || msg.starts_with("Notas:"),
        "{msg}"
    );

    // Deletions travel too.
    std::fs::remove_file(a.join("dos.md")).unwrap();
    sync(&a).unwrap();
    assert!(!remote_files(&remote).contains(&"dos.md".to_string()));

    let st = status(&a);
    assert_eq!((st.ahead, st.behind, st.dirty_files), (0, 0, 0));
}

#[test]
fn conflicts_keep_both_versions() {
    let t = tmp();
    let remote = bare(t.path());
    let a = t.path().join("a");
    write(&a.join("nota.md"), "línea\n");
    write(&a.join("borrar.md"), "original\n");
    write(&a.join("img.png"), "PNG0");
    connect(&a, &file_url(&remote)).unwrap();
    let b = clone(t.path(), &remote, "b");

    write(&b.join("nota.md"), "versión remota\n");
    write(&b.join("borrar.md"), "editado en remoto\n");
    write(&b.join("img.png"), "PNG-remote");
    push_from(&b, "remote edits");

    write(&a.join("nota.md"), "versión local\n");
    std::fs::remove_file(a.join("borrar.md")).unwrap();
    write(&a.join("img.png"), "PNG-local");
    let rep = sync(&a).unwrap();
    assert!(rep.pushed);
    assert_eq!(rep.conflicts.len(), 3, "{rep:?}");

    // Local versions in place, remote ones beside them.
    assert_eq!(read(&a.join("nota.md")), "versión local\n");
    assert_eq!(read(&a.join("img.png")), "PNG-local");
    assert!(!a.join("borrar.md").exists());
    let copies = conflict_copies(&a);
    assert_eq!(copies.len(), 3, "{copies:?}");
    let find = |prefix: &str, ext: &str| {
        copies
            .iter()
            .find(|c| c.starts_with(prefix) && c.ends_with(ext))
            .unwrap_or_else(|| panic!("{prefix}…{ext} in {copies:?}"))
            .clone()
    };
    assert_eq!(read(&a.join(find("nota (", ".md"))), "versión remota\n");
    assert_eq!(
        read(&a.join(find("borrar (", ".md"))),
        "editado en remoto\n"
    );
    assert_eq!(read(&a.join(find("img (", ".png"))), "PNG-remote");

    // The resolution reached the remote and the other machine gets it cleanly.
    let files = remote_files(&remote);
    for c in &copies {
        assert!(files.contains(c), "{c} not pushed: {files:?}");
    }
    git(&b, &["pull", "-q", "--no-rebase"]);
    assert_eq!(read(&b.join("nota.md")), "versión local\n");
    assert!(!operation_in_progress(&Git::new(&a).unwrap()));
    assert_eq!(status(&a).dirty_files, 0);
}

#[test]
fn modified_here_deleted_there_keeps_local() {
    let t = tmp();
    let remote = bare(t.path());
    let a = t.path().join("a");
    write(&a.join("x.md"), "base\n");
    connect(&a, &file_url(&remote)).unwrap();
    let b = clone(t.path(), &remote, "b");
    std::fs::remove_file(b.join("x.md")).unwrap();
    push_from(&b, "delete");
    write(&a.join("x.md"), "editado aquí\n");
    let rep = sync(&a).unwrap();
    assert!(rep.conflicts.is_empty());
    assert_eq!(read(&a.join("x.md")), "editado aquí\n");
    assert_eq!(remote_file(&remote, "x.md"), "editado aquí\n");
}

#[test]
fn push_to_new_branch_on_empty_remote_after_init() {
    // A repo the user already had, with no upstream, connected to an empty remote.
    let t = tmp();
    let remote = bare(t.path());
    let a = t.path().join("a");
    write(&a.join("n.md"), "n\n");
    git(&a, &["init", "-q", "-b", "main"]);
    git(&a, &["add", "-A"]);
    git(&a, &["commit", "-q", "-m", "mine"]);
    git(&a, &["remote", "add", "origin", &file_url(&remote)]);
    let rep = sync(&a).unwrap();
    assert!(rep.pushed && !rep.committed);
    assert_eq!(remote_file(&remote, "n.md"), "n\n");
    assert!(
        git(&a, &["rev-parse", "--abbrev-ref", "@{u}"]).contains("origin/main"),
        "upstream set"
    );
}

#[test]
fn nesting_is_detected() {
    let t = tmp();
    let remote = bare(t.path());
    let outer = t.path().join("outer");
    write(&outer.join("a.md"), "a\n");
    git(&outer, &["init", "-q"]);
    let inner = outer.join("sub");
    write(&inner.join("b.md"), "b\n");

    let st = status(&inner);
    assert!(!st.is_repo);
    assert!(st
        .nested_in
        .as_deref()
        .is_some_and(|p| same_path(p, &outer)));
    match connect(&inner, &file_url(&remote)).unwrap_err().kind {
        ErrorKind::Nested(p) => assert!(same_path(&p, &outer)),
        k => panic!("{k:?}"),
    }
    assert!(matches!(
        sync(&inner).unwrap_err().kind,
        ErrorKind::Nested(_)
    ));

    // A folder that contains a repository below it.
    let parent = t.path().join("parent");
    let child = parent.join("deep/child");
    write(&child.join("c.md"), "c\n");
    git(&child, &["init", "-q"]);
    match connect(&parent, &file_url(&remote)).unwrap_err().kind {
        ErrorKind::NestedBelow(p) => assert!(same_path(&p, &child)),
        k => panic!("{k:?}"),
    }
    assert!(!parent.join(".git").exists());
    assert_eq!(repo_below(&child), None);
}

#[test]
fn errors_are_mapped() {
    let t = tmp();
    let plain = t.path().join("plain");
    write(&plain.join("a.md"), "a\n");
    assert_eq!(sync(&plain).unwrap_err().kind, ErrorKind::NotRepo);
    assert_eq!(
        sync(&t.path().join("missing")).unwrap_err().kind,
        ErrorKind::NotFolder
    );

    // No remote.
    git(&plain, &["init", "-q"]);
    assert_eq!(sync(&plain).unwrap_err().kind, ErrorKind::NoRemote);

    // Remote that does not exist: the error says so and a fresh init is rolled back.
    let fresh = t.path().join("fresh");
    write(&fresh.join("a.md"), "a\n");
    let missing = file_url(&t.path().join("nope.git"));
    assert_eq!(
        connect(&fresh, &missing).unwrap_err().kind,
        ErrorKind::RepoNotFound
    );
    assert!(!fresh.join(".git").exists());
    assert_eq!(
        connect(&fresh, "no es un repo").unwrap_err().kind,
        ErrorKind::BadRemote
    );

    // Detached HEAD.
    let remote = bare(t.path());
    let a = t.path().join("a");
    write(&a.join("n.md"), "1\n");
    connect(&a, &file_url(&remote)).unwrap();
    write(&a.join("n.md"), "2\n");
    sync(&a).unwrap();
    git(&a, &["checkout", "-q", "--detach", "HEAD~1"]);
    assert_eq!(sync(&a).unwrap_err().kind, ErrorKind::Detached);
    git(&a, &["checkout", "-q", "main"]);

    // Merge in progress.
    let gd = a.join(".git");
    std::fs::write(gd.join("MERGE_HEAD"), git(&a, &["rev-parse", "HEAD"])).unwrap();
    assert_eq!(sync(&a).unwrap_err().kind, ErrorKind::InProgress);
    std::fs::remove_file(gd.join("MERGE_HEAD")).unwrap();

    // One operation per folder.
    let lock = FolderLock::take(&a).unwrap();
    assert!(is_busy(&a));
    assert_eq!(sync(&a).unwrap_err().kind, ErrorKind::Busy);
    drop(lock);
    assert!(!is_busy(&a));
    sync(&a).unwrap();

    // Invalid names are refused before touching anything.
    assert_eq!(
        create_github_repo(&plain, "mal nombre", true, "")
            .unwrap_err()
            .kind,
        ErrorKind::BadName
    );
}

#[test]
fn disconnect_keeps_git_unless_asked() {
    let t = tmp();
    let remote = bare(t.path());
    let a = t.path().join("a");
    write(&a.join("n.md"), "1\n");
    connect(&a, &file_url(&remote)).unwrap();
    assert!(status(&a).last_sync.is_some());
    disconnect(&a, false).unwrap();
    assert!(a.join(".git").is_dir());
    assert!(status(&a).last_sync.is_none());
    disconnect(&a, true).unwrap();
    assert!(!a.join(".git").exists());
    assert!(a.join("n.md").exists());
    assert!(!status(&a).is_repo);
}

#[test]
fn gitignore_is_written_once() {
    let t = tmp();
    assert!(ensure_gitignore(t.path()).unwrap());
    assert!(!ensure_gitignore(t.path()).unwrap());
    let g = read(&t.path().join(".gitignore"));
    for p in [
        ".obsidian/workspace*.json",
        ".trash/",
        "*.notas-tmp",
        ".DS_Store",
    ] {
        assert!(g.contains(p), "{p}");
    }
}

#[test]
fn urls() {
    for r in [
        "https://github.com/Irico17/notas.git",
        "https://github.com/Irico17/notas",
        "git@github.com:Irico17/notas.git",
        "ssh://git@github.com/Irico17/notas.git",
        "https://x-access-token@github.com/Irico17/notas.git",
    ] {
        assert_eq!(
            web_url(r).as_deref(),
            Some("https://github.com/Irico17/notas"),
            "{r}"
        );
    }
    assert_eq!(web_url("https://gitlab.com/a/b.git"), None);
    assert_eq!(web_url("file:///C:/x/remote.git"), None);
    assert_eq!(
        normalize_remote(" Irico17/notas ").unwrap(),
        "https://github.com/Irico17/notas.git"
    );
    assert_eq!(
        normalize_remote("https://github.com/a/b/").unwrap(),
        "https://github.com/a/b"
    );
    assert_eq!(
        normalize_remote("git@github.com:a/b.git").unwrap(),
        "git@github.com:a/b.git"
    );
    assert!(normalize_remote("").is_err());
    assert!(normalize_remote("a/b/c").is_err());
    assert_eq!(
        file_web_url("https://github.com/a/b", "main", "Diario/2026 12 17 ñ.md"),
        "https://github.com/a/b/blob/main/Diario/2026%2012%2017%20%C3%B1.md"
    );
}

#[test]
fn conflict_names_are_unique() {
    let t = tmp();
    let n1 = conflict_name(t.path(), "dir/Nota.md");
    assert!(
        n1.starts_with("dir/Nota (confl") && n1.ends_with(").md"),
        "{n1}"
    );
    write(&t.path().join(&n1), "x");
    let n2 = conflict_name(t.path(), "dir/Nota.md");
    assert_ne!(n1, n2);
    assert!(n2.ends_with(" 2).md"), "{n2}");
    let dot = conflict_name(t.path(), ".gitignore");
    assert!(dot.starts_with(".gitignore (confl"), "{dot}");
}

#[test]
fn clone_then_sync_both_ways() {
    let t = tmp();
    let remote = bare(t.path());
    let a = clone(t.path(), &remote, "a");
    write(&a.join("idea.md"), "# Idea\n");
    write(&a.join("Proyectos/plan.md"), "plan\n");
    push_from(&a, "first");

    let parent = t.path().join("otra-pc");
    std::fs::create_dir_all(&parent).unwrap();
    let ctl = CloneControl::new();
    let dir = clone_repo_with(&file_url(&remote), &parent, "Mis notas", &ctl).unwrap();
    assert_eq!(dir, parent.join("Mis notas"));
    assert_eq!(read(&dir.join("Proyectos/plan.md")), "plan\n");
    let st = status(&dir);
    assert!(st.connected() && st.last_sync.is_some(), "{st:?}");
    assert_eq!(st.branch.as_deref(), Some("main"));

    // The clone syncs like any connected folder.
    write(&dir.join("nueva.md"), "desde la otra pc\n");
    let rep = sync(&dir).unwrap();
    assert!(rep.committed && rep.pushed);
    assert!(remote_files(&remote).contains(&"nueva.md".to_string()));
}

#[test]
fn clone_into_existing_empty_folder_but_not_a_full_one() {
    let t = tmp();
    let remote = bare(t.path());
    let a = clone(t.path(), &remote, "a");
    write(&a.join("x.md"), "x\n");
    push_from(&a, "x");

    let empty = t.path().join("vacia");
    std::fs::create_dir_all(&empty).unwrap();
    clone_repo(&file_url(&remote), t.path(), "vacia").unwrap();
    assert!(empty.join("x.md").is_file());

    let full = t.path().join("llena");
    write(&full.join("mia.md"), "mía\n");
    let e = clone_repo(&file_url(&remote), t.path(), "llena").unwrap_err();
    assert!(matches!(e.kind, ErrorKind::TargetNotEmpty(_)), "{e:?}");
    assert_eq!(read(&full.join("mia.md")), "mía\n");
}

#[test]
fn clone_failure_rolls_back() {
    let t = tmp();
    let missing = t.path().join("no-existe.git");
    let e = clone_repo(&file_url(&missing), t.path(), "dest").unwrap_err();
    assert!(
        matches!(e.kind, ErrorKind::RepoNotFound | ErrorKind::Other),
        "{e:?}"
    );
    assert!(!t.path().join("dest").exists());

    // Existing empty folder: kept, still empty.
    let keep = t.path().join("keep");
    std::fs::create_dir_all(&keep).unwrap();
    assert!(clone_repo(&file_url(&missing), t.path(), "keep").is_err());
    assert!(keep.is_dir() && std::fs::read_dir(&keep).unwrap().next().is_none());
}

#[test]
fn clone_checks_its_inputs() {
    let t = tmp();
    let remote = bare(t.path());
    let url = file_url(&remote);
    for bad in ["", "a/b", "a\\b", "..", "x:y", "nota?"] {
        let e = clone_repo(&url, t.path(), bad).unwrap_err();
        assert_eq!(e.kind, ErrorKind::BadFolderName, "{bad}");
    }
    let e = clone_repo(&url, &t.path().join("nope"), "x").unwrap_err();
    assert_eq!(e.kind, ErrorKind::NotFolder);
    assert_eq!(
        clone_repo("", t.path(), "x").unwrap_err().kind,
        ErrorKind::BadRemote
    );
    // Inside another repository: refused.
    let a = clone(t.path(), &remote, "a");
    let e = clone_repo(&url, &a, "dentro").unwrap_err();
    assert!(matches!(e.kind, ErrorKind::Nested(_)), "{e:?}");
    assert!(!a.join("dentro").exists());
}

#[test]
fn clone_of_an_empty_remote() {
    let t = tmp();
    let remote = bare(t.path());
    let dir = clone_repo(&file_url(&remote), t.path(), "nueva").unwrap();
    assert!(status(&dir).connected());
    write(&dir.join("primera.md"), "hola\n");
    let rep = sync(&dir).unwrap();
    assert!(rep.pushed);
    assert_eq!(remote_file(&remote, "primera.md"), "hola\n");
}

#[test]
fn clone_can_be_cancelled() {
    let t = tmp();
    let remote = bare(t.path());
    let ctl = CloneControl::new();
    ctl.cancel();
    let e = clone_repo_with(&file_url(&remote), t.path(), "c", &ctl).unwrap_err();
    assert_eq!(e.kind, ErrorKind::Cancelled);
    assert!(!t.path().join("c").exists());
}

#[test]
fn clone_helpers() {
    assert_eq!(repo_folder_name("Irico17/notas"), "notas");
    assert_eq!(
        repo_folder_name("https://github.com/a/Mis-Notas.git/"),
        "Mis-Notas"
    );
    assert_eq!(repo_folder_name("git@github.com:a/b.git"), "b");
    assert_eq!(repo_folder_name("C:\\r\\vault.git"), "vault");
    assert_eq!(
        parse_progress("Receiving objects:  45% (450/1000), 1.20 MiB | 2.00 MiB/s"),
        Some((ClonePhase::Receiving, 45))
    );
    assert_eq!(
        parse_progress("remote: Compressing objects: 100% (3/3), done."),
        Some((ClonePhase::Preparing, 100))
    );
    assert_eq!(
        parse_progress("Resolving deltas:   7% (1/14)"),
        Some((ClonePhase::Resolving, 7))
    );
    assert_eq!(
        parse_progress("Updating files:  50% (5/10)"),
        Some((ClonePhase::CheckingOut, 50))
    );
    assert_eq!(parse_progress("Cloning into 'x'..."), None);
    assert_eq!(
        process::last_line(b"a\r b 10%\r\n\r\n"),
        Some("b 10%".into())
    );
}

#[test]
fn history_of_a_note_follows_renames() {
    let t = tmp();
    let repo = t.path().join("vault");
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    // Not committed yet: no history, no error.
    write(&repo.join("Notas/a b.md"), "uno\n");
    assert!(file_history(&repo, "Notas/a b.md").unwrap().is_empty());
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-q", "-m", "primera"]);
    write(&repo.join("Notas/a b.md"), "uno\ndos\n");
    git(&repo, &["commit", "-q", "-am", "segunda"]);
    git(&repo, &["mv", "Notas/a b.md", "Notas/c d.md"]);
    git(&repo, &["commit", "-q", "-m", "renombrada"]);
    write(&repo.join("Notas/c d.md"), "uno\ndos\ntres\n");
    git(&repo, &["commit", "-q", "-am", "tercera"]);
    write(&repo.join("otra.md"), "x\n");
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-q", "-m", "otra nota"]);

    assert_eq!(
        repo_root(&repo.join("Notas/c d.md")).map(|p| same_path(&p, &repo)),
        Some(true)
    );
    let h = file_history(&repo, "Notas/c d.md").unwrap();
    let summaries: Vec<&str> = h.iter().map(|c| c.summary.as_str()).collect();
    assert_eq!(summaries, ["tercera", "renombrada", "segunda", "primera"]);
    assert_eq!(h[0].author, "Notas Test");
    assert!(h[0].time_ms > 0);
    assert_eq!(h[3].path, "Notas/a b.md");
    assert_eq!(
        file_at(&repo, &h[2].id, &h[2].path)
            .unwrap()
            .replace("\r\n", "\n"),
        "uno\ndos\n"
    );
    assert_eq!(
        file_at(&repo, &h[3].id, &h[3].path)
            .unwrap()
            .replace("\r\n", "\n"),
        "uno\n"
    );
    assert!(file_at(&repo, &h[3].id, "Notas/c d.md").is_err());
    // From a subfolder of the repository.
    let sub = file_history(&repo.join("Notas"), "c d.md").unwrap();
    assert_eq!(sub.len(), 4);
    // Reading history never changes the repository.
    assert_eq!(git(&repo, &["status", "--porcelain"]), "");
}
