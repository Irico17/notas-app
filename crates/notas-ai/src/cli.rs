use std::ffi::OsStr;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::prompts::{msg, msg_with, Lang, SYSTEM};
use crate::{Error, Result};

const TIMEOUT: Duration = Duration::from_secs(120);
/// Tools the CLI must not use: the request is only a text transformation.
pub const DISALLOWED_TOOLS: &str =
    "Bash,PowerShell,Edit,Write,NotebookEdit,Read,Glob,Grep,WebFetch,WebSearch,Task,Agent";

#[cfg(windows)]
const NAMES: &[&str] = &["claude.exe", "claude.cmd"];
#[cfg(not(windows))]
const NAMES: &[&str] = &["claude"];

fn find_in_dir(dir: &Path) -> Option<PathBuf> {
    NAMES.iter().map(|n| dir.join(n)).find(|p| p.is_file())
}

/// Locate the `claude` executable: PATH first, then common install locations.
/// `path` is the PATH value, `home` the user's home dir, `appdata` %APPDATA% (Windows).
pub fn find_claude_with(
    path: Option<&OsStr>,
    home: Option<&Path>,
    appdata: Option<&Path>,
) -> Option<PathBuf> {
    let mut dirs: Vec<PathBuf> = path
        .map(|p| {
            std::env::split_paths(p)
                .filter(|d| !d.as_os_str().is_empty())
                .collect()
        })
        .unwrap_or_default();
    if let Some(h) = home {
        dirs.push(h.join(".local").join("bin"));
        dirs.push(h.join(".claude").join("local"));
        dirs.push(h.join(".npm-global").join("bin"));
    }
    if let Some(a) = appdata {
        dirs.push(a.join("npm"));
    }
    dirs.push(PathBuf::from("/opt/homebrew/bin"));
    dirs.push(PathBuf::from("/usr/local/bin"));
    dirs.iter().find_map(|d| find_in_dir(d))
}

/// `find_claude_with` using the real environment.
pub fn find_claude() -> Option<PathBuf> {
    let home = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from);
    let appdata = std::env::var_os("APPDATA").map(PathBuf::from);
    find_claude_with(
        std::env::var_os("PATH").as_deref(),
        home.as_deref(),
        appdata.as_deref(),
    )
}

pub fn claude_code_available() -> bool {
    find_claude().is_some()
}

pub fn build_prompt(user: &str) -> String {
    format!("{SYSTEM}\n\n{user}")
}

pub fn build_args() -> Vec<&'static str> {
    // --disallowedTools last: it accepts several values
    vec![
        "-p",
        "--output-format",
        "text",
        "--disallowedTools",
        DISALLOWED_TOOLS,
    ]
}

pub fn run_cli(user: &str, l: Lang) -> Result<String> {
    let exe = find_claude().ok_or_else(|| Error(msg(l, "cli_missing").into()))?;
    run_with(&exe, &build_args(), &build_prompt(user), TIMEOUT, l)
}

pub(crate) fn run_with(
    exe: &Path,
    args: &[&str],
    prompt: &str,
    timeout: Duration,
    l: Lang,
) -> Result<String> {
    let cli_err = |m: &str| Error(msg_with(l, "cli_error", &[("msg", m)]));
    let mut cmd = Command::new(exe);
    cmd.args(args)
        .current_dir(std::env::temp_dir())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let mut child = cmd.spawn().map_err(|e| cli_err(&e.kind().to_string()))?;

    let mut stdin = child.stdin.take();
    let data = prompt.as_bytes().to_vec();
    let writer = std::thread::spawn(move || {
        if let Some(s) = stdin.as_mut() {
            let _ = s.write_all(&data);
        }
        drop(stdin);
    });
    let mut out = child.stdout.take();
    let mut err = child.stderr.take();
    let rout = std::thread::spawn(move || {
        let mut b = Vec::new();
        if let Some(o) = out.as_mut() {
            let _ = o.read_to_end(&mut b);
        }
        b
    });
    let rerr = std::thread::spawn(move || {
        let mut b = Vec::new();
        if let Some(o) = err.as_mut() {
            let _ = o.read_to_end(&mut b);
        }
        b
    });

    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break s,
            Ok(None) => {
                if start.elapsed() >= timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(Error(msg(l, "cli_timeout").into()));
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(e) => return Err(cli_err(&e.kind().to_string())),
        }
    };
    let _ = writer.join();
    let stdout = String::from_utf8_lossy(&rout.join().unwrap_or_default())
        .trim()
        .to_string();
    let stderr = String::from_utf8_lossy(&rerr.join().unwrap_or_default())
        .trim()
        .to_string();
    if !status.success() || stdout.is_empty() {
        let tail = |s: &str| {
            let n = s.chars().count();
            s.chars().skip(n.saturating_sub(400)).collect::<String>()
        };
        let m = [tail(&stderr), tail(&stdout)]
            .into_iter()
            .find(|s| !s.is_empty())
            .unwrap_or_else(|| format!("exit {}", status.code().unwrap_or(-1)));
        return Err(cli_err(&m));
    }
    Ok(stdout)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Tmp(PathBuf);
    impl Tmp {
        fn new() -> Tmp {
            use std::sync::atomic::{AtomicUsize, Ordering};
            static N: AtomicUsize = AtomicUsize::new(0);
            let p = std::env::temp_dir().join(format!(
                "notas-ai-test-{}-{}",
                std::process::id(),
                N.fetch_add(1, Ordering::SeqCst)
            ));
            std::fs::create_dir_all(&p).unwrap();
            Tmp(p)
        }
        fn path(&self) -> &Path {
            &self.0
        }
    }
    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn touch(dir: &Path, name: &str) -> PathBuf {
        std::fs::create_dir_all(dir).unwrap();
        let p = dir.join(name);
        std::fs::write(&p, "x").unwrap();
        p
    }

    #[test]
    fn finds_on_path() {
        let t = Tmp::new();
        let p = touch(t.path(), NAMES[0]);
        let path = std::env::join_paths([t.path()]).unwrap();
        assert_eq!(find_claude_with(Some(&path), None, None), Some(p));
    }

    #[test]
    fn finds_in_home_local_bin() {
        let t = Tmp::new();
        let p = touch(&t.path().join(".local").join("bin"), NAMES[0]);
        let found = find_claude_with(None, Some(t.path()), None);
        assert_eq!(found, Some(p));
    }

    #[test]
    fn finds_in_appdata_npm_and_claude_local() {
        let t = Tmp::new();
        let name = *NAMES.last().unwrap();
        let p = touch(&t.path().join("npm"), name);
        assert_eq!(find_claude_with(None, None, Some(t.path())), Some(p));
        let h = Tmp::new();
        let p2 = touch(&h.path().join(".claude").join("local"), NAMES[0]);
        assert_eq!(find_claude_with(None, Some(h.path()), None), Some(p2));
    }

    #[test]
    fn path_wins_over_fallbacks_and_none_when_missing() {
        let a = Tmp::new();
        let h = Tmp::new();
        let pa = touch(a.path(), NAMES[0]);
        touch(&h.path().join(".local").join("bin"), NAMES[0]);
        let path = std::env::join_paths([a.path()]).unwrap();
        assert_eq!(
            find_claude_with(Some(&path), Some(h.path()), None),
            Some(pa)
        );
        let empty = Tmp::new();
        let path = std::env::join_paths([empty.path()]).unwrap();
        // only assert None when the system fallbacks don't exist
        if !Path::new("/usr/local/bin/claude").exists()
            && !Path::new("/opt/homebrew/bin/claude").exists()
        {
            assert_eq!(
                find_claude_with(Some(&path), Some(empty.path()), Some(empty.path())),
                None
            );
        }
    }

    #[test]
    fn args_and_prompt() {
        let a = build_args();
        assert_eq!(&a[..3], &["-p", "--output-format", "text"]);
        assert_eq!(a[3], "--disallowedTools");
        assert!(a[4].contains("Bash") && a[4].contains("WebSearch"));
        assert!(build_prompt("U").ends_with("\n\nU"));
        assert!(build_prompt("U").starts_with("You edit notes"));
    }

    #[test]
    fn missing_exe_is_error() {
        let e = run_with(
            Path::new("definitely-not-here-xyz"),
            &[],
            "x",
            Duration::from_secs(2),
            Lang::En,
        )
        .unwrap_err();
        assert!(e.0.starts_with("Claude Code failed"));
    }
}
