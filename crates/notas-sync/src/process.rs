//! Running `git` / `gh`: discovery, no console window, timeouts, non-interactive environment.

use std::ffi::OsStr;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::error::{classify, Error, ErrorKind, Result};

/// Local git commands (status, add, commit…).
pub const LOCAL: Duration = Duration::from_secs(60);
/// Network commands (fetch, push, gh repo create).
pub const NETWORK: Duration = Duration::from_secs(180);
/// `git clone` of a whole repository (large repos on slow links; it can be cancelled).
pub const CLONE: Duration = Duration::from_secs(30 * 60);

/// Live control of a long command: cancel flag and the last progress line git printed.
pub struct Live<'a> {
    pub cancel: &'a AtomicBool,
    pub progress: &'a Mutex<String>,
}

/// Last non-empty `\r` / `\n` separated segment of `buf`.
pub fn last_line(buf: &[u8]) -> Option<String> {
    String::from_utf8_lossy(buf)
        .split(['\r', '\n'])
        .map(str::trim)
        .rfind(|l| !l.is_empty())
        .map(str::to_string)
}

/// Output of a finished command.
#[derive(Debug)]
pub struct Out {
    pub ok: bool,
    pub stdout: Vec<u8>,
    pub stderr: String,
}

impl Out {
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.stdout).trim().to_string()
    }
}

fn exe_names(tool: &str) -> Vec<String> {
    if cfg!(windows) {
        vec![format!("{tool}.exe"), format!("{tool}.cmd")]
    } else {
        vec![tool.to_string()]
    }
}

/// Finds `tool` in PATH, then in the usual install folders (GUI apps on macOS do not get the
/// shell's PATH).
pub fn find_tool(tool: &str) -> Option<PathBuf> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    // macOS: prefer real installs over /usr/bin/git, which is a shim that may pop up the
    // "install developer tools" dialog.
    if cfg!(target_os = "macos") {
        dirs.push(PathBuf::from("/opt/homebrew/bin"));
        dirs.push(PathBuf::from("/usr/local/bin"));
    }
    if let Some(p) = std::env::var_os("PATH") {
        dirs.extend(std::env::split_paths(&p).filter(|d| !d.as_os_str().is_empty()));
    }
    if cfg!(windows) {
        for base in [
            "ProgramFiles",
            "ProgramW6432",
            "ProgramFiles(x86)",
            "LOCALAPPDATA",
        ] {
            if let Some(b) = std::env::var_os(base) {
                let b = PathBuf::from(b);
                dirs.push(b.join("Git").join("cmd"));
                dirs.push(b.join("GitHub CLI"));
                dirs.push(b.join("Programs").join("Git").join("cmd"));
                dirs.push(b.join("Programs").join("GitHub CLI"));
            }
        }
    } else {
        dirs.push(PathBuf::from("/usr/local/bin"));
        dirs.push(PathBuf::from("/usr/bin"));
    }
    let names = exe_names(tool);
    dirs.iter()
        .flat_map(|d| names.iter().map(move |n| d.join(n)))
        .find(|p| p.is_file())
}

pub fn git_path() -> Option<&'static Path> {
    static GIT: OnceLock<Option<PathBuf>> = OnceLock::new();
    GIT.get_or_init(|| find_tool("git")).as_deref()
}

pub fn gh_path() -> Option<&'static Path> {
    static GH: OnceLock<Option<PathBuf>> = OnceLock::new();
    GH.get_or_init(|| find_tool("gh")).as_deref()
}

/// Environment that keeps git from ever waiting for input and makes its messages parseable.
fn base_env(cmd: &mut Command) {
    for k in ["GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE", "GIT_PREFIX"] {
        cmd.env_remove(k);
    }
    cmd.env("GIT_TERMINAL_PROMPT", "0")
        .env("GCM_INTERACTIVE", "never")
        .env("GIT_MERGE_AUTOEDIT", "no")
        .env("GIT_EDITOR", "true")
        .env("GIT_LITERAL_PATHSPECS", "1")
        .env("LC_ALL", "C")
        .env("LANGUAGE", "C")
        .env("GH_PROMPT_DISABLED", "1")
        .env("GH_NO_UPDATE_NOTIFIER", "1");
}

#[cfg(windows)]
fn no_window(cmd: &mut Command) {
    use std::os::windows::process::CommandExt;
    cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
}
#[cfg(not(windows))]
fn no_window(_: &mut Command) {}

/// Runs `exe args…` in `cwd` with extra `envs`, killing it after `timeout`.
pub fn run<S: AsRef<OsStr>>(
    exe: &Path,
    args: &[S],
    cwd: Option<&Path>,
    envs: &[(String, String)],
    timeout: Duration,
) -> Result<Out> {
    run_live(exe, args, cwd, envs, timeout, None)
}

/// [`run`] with an optional cancel flag (kills the process → [`ErrorKind::Cancelled`]) and
/// live progress (stderr is read as it arrives).
pub fn run_live<S: AsRef<OsStr>>(
    exe: &Path,
    args: &[S],
    cwd: Option<&Path>,
    envs: &[(String, String)],
    timeout: Duration,
    live: Option<Live<'_>>,
) -> Result<Out> {
    let mut cmd = Command::new(exe);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(d) = cwd {
        cmd.current_dir(d);
    }
    base_env(&mut cmd);
    for (k, v) in envs {
        cmd.env(k, v);
    }
    no_window(&mut cmd);
    let mut child = cmd.spawn().map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            Error::new(ErrorKind::GitMissing, e.to_string())
        } else {
            Error::new(ErrorKind::Other, e.to_string())
        }
    })?;
    let mut out = child.stdout.take();
    let mut err = child.stderr.take();
    let rout = std::thread::spawn(move || {
        let mut b = Vec::new();
        if let Some(o) = out.as_mut() {
            let _ = o.read_to_end(&mut b);
        }
        b
    });
    let progress: Option<std::sync::Arc<Mutex<Vec<u8>>>> = live
        .as_ref()
        .map(|_| std::sync::Arc::new(Mutex::new(Vec::new())));
    let shared = progress.clone();
    let rerr = std::thread::spawn(move || {
        let mut b = Vec::new();
        if let Some(o) = err.as_mut() {
            let mut chunk = [0u8; 4096];
            loop {
                match o.read(&mut chunk) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        b.extend_from_slice(&chunk[..n]);
                        if let Some(s) = &shared {
                            let tail = &b[b.len().saturating_sub(512)..];
                            *s.lock().unwrap_or_else(|e| e.into_inner()) = tail.to_vec();
                        }
                    }
                }
            }
        }
        b
    });
    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break s,
            Ok(None) => {
                if let Some(l) = &live {
                    if l.cancel.load(Ordering::Relaxed) {
                        let _ = child.kill();
                        let _ = child.wait();
                        return Err(Error::new(ErrorKind::Cancelled, "cancelled"));
                    }
                    if let Some(p) = &progress {
                        let tail = p.lock().unwrap_or_else(|e| e.into_inner()).clone();
                        if let Some(line) = last_line(&tail) {
                            *l.progress.lock().unwrap_or_else(|e| e.into_inner()) = line;
                        }
                    }
                }
                if start.elapsed() >= timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(Error::new(
                        ErrorKind::Timeout,
                        format!("{} timed out", exe.display()),
                    ));
                }
                std::thread::sleep(Duration::from_millis(15));
            }
            Err(e) => return Err(Error::new(ErrorKind::Other, e.to_string())),
        }
    };
    log::trace!("{} finished in {:?}", exe.display(), start.elapsed());
    let stdout = rout.join().unwrap_or_default();
    let stderr = String::from_utf8_lossy(&rerr.join().unwrap_or_default()).into_owned();
    Ok(Out {
        ok: status.success(),
        stdout,
        stderr,
    })
}

/// A git runner bound to a working directory, with the auth environment of the moment.
pub struct Git {
    pub dir: PathBuf,
    pub envs: Vec<(String, String)>,
}

impl Git {
    pub fn new(dir: &Path) -> Result<Git> {
        git_path().ok_or_else(|| Error::new(ErrorKind::GitMissing, "git not found"))?;
        Ok(Git {
            dir: dir.to_path_buf(),
            envs: Vec::new(),
        })
    }

    fn full_args<'a>(&self, args: &[&'a str]) -> Vec<&'a str> {
        let mut v = vec![
            "-c",
            "core.quotepath=false",
            "-c",
            "commit.gpgsign=false",
            "-c",
            "core.longpaths=true",
        ];
        v.extend_from_slice(args);
        v
    }

    /// Runs git; returns the output whatever the exit code.
    pub fn raw(&self, args: &[&str], timeout: Duration) -> Result<Out> {
        let exe = git_path().ok_or_else(|| Error::new(ErrorKind::GitMissing, "git not found"))?;
        log::debug!("git {}", args.join(" "));
        run(
            exe,
            &self.full_args(args),
            Some(&self.dir),
            &self.envs,
            timeout,
        )
    }

    /// Runs a local git command; a non-zero exit is an error.
    pub fn ok(&self, args: &[&str]) -> Result<Out> {
        self.check(args, LOCAL)
    }

    /// Runs git with `timeout`; a non-zero exit is an error classified from stderr.
    pub fn check(&self, args: &[&str], timeout: Duration) -> Result<Out> {
        let out = self.raw(args, timeout)?;
        if out.ok {
            Ok(out)
        } else {
            log::warn!("git {} failed: {}", args.join(" "), out.stderr.trim());
            Err(Error::new(classify(&out.stderr), out.stderr.trim()))
        }
    }

    /// Trimmed stdout of a successful command, `None` on failure.
    pub fn get(&self, args: &[&str]) -> Option<String> {
        self.raw(args, LOCAL)
            .ok()
            .filter(|o| o.ok)
            .map(|o| o.text())
            .filter(|s| !s.is_empty())
    }
}
