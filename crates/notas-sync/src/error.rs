//! Errors with a stable kind (the UI turns some kinds into guidance) and a localized message.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU8, Ordering};

use notas_core::Lang;

static LANG: AtomicU8 = AtomicU8::new(0);

/// Language of `Error`'s `Display`, commit messages and conflict file names.
pub fn set_lang(lang: Lang) {
    LANG.store(
        match lang {
            Lang::Es => 0,
            Lang::En => 1,
        },
        Ordering::Relaxed,
    );
}

/// Current language (see [`set_lang`]).
pub fn lang() -> Lang {
    if LANG.load(Ordering::Relaxed) == 1 {
        Lang::En
    } else {
        Lang::Es
    }
}

/// What went wrong.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErrorKind {
    /// `git` is not installed / not found.
    GitMissing,
    /// No way to create a GitHub repo: GitHub CLI missing or not logged in, and no token.
    GhMissing,
    /// The folder does not exist.
    NotFolder,
    /// The folder is not the root of a git repository.
    NotRepo,
    /// The folder is inside another repository (its root).
    Nested(PathBuf),
    /// The folder contains another repository below it.
    NestedBelow(PathBuf),
    /// No `origin` remote.
    NoRemote,
    /// The folder already has an `origin` remote (its URL).
    RemoteExists(String),
    /// HEAD is detached.
    Detached,
    /// A merge or rebase is in progress.
    InProgress,
    /// A sync of this folder is already running.
    Busy,
    /// Authentication / permission failure.
    Auth,
    /// Network unreachable.
    Offline,
    /// A command took too long.
    Timeout,
    /// The remote repository does not exist (or is not visible with these credentials).
    RepoNotFound,
    /// A repository with that name already exists on the account.
    NameTaken,
    /// The remote URL / `owner/repo` is not valid.
    BadRemote,
    /// The GitHub token was rejected.
    BadToken,
    /// The repository name is not valid on GitHub.
    BadName,
    /// The destination folder of a clone exists and is not empty.
    TargetNotEmpty(PathBuf),
    /// The folder name for a clone is not valid (empty, separators, reserved characters).
    BadFolderName,
    /// The user cancelled the operation.
    Cancelled,
    /// Anything else (detail has git's message).
    Other,
}

/// A sync error: a kind plus the raw detail (git's stderr, HTTP body…), for logs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    /// Kind.
    pub kind: ErrorKind,
    /// Raw detail (may be empty).
    pub detail: String,
}

/// `Result` of this crate.
pub type Result<T> = std::result::Result<T, Error>;

impl Error {
    /// New error.
    pub fn new(kind: ErrorKind, detail: impl Into<String>) -> Error {
        Error {
            kind,
            detail: detail.into(),
        }
    }

    /// Short friendly message in `lang` (with git's last line for `Other`).
    pub fn message(&self, lang: Lang) -> String {
        let es = lang == Lang::Es;
        let pick = |a: &str, b: &str| if es { a.to_string() } else { b.to_string() };
        match &self.kind {
            ErrorKind::GitMissing => pick(
                "No se encontró Git. Instálalo desde https://git-scm.com y vuelve a intentarlo.",
                "Git was not found. Install it from https://git-scm.com and try again.",
            ),
            ErrorKind::GhMissing => pick(
                "Para crear repositorios instala GitHub CLI (https://cli.github.com) y ejecuta `gh auth login`, o guarda un token de GitHub en Configuración › Sincronización.",
                "To create repositories install GitHub CLI (https://cli.github.com) and run `gh auth login`, or save a GitHub token in Settings › Sync.",
            ),
            ErrorKind::NotFolder => pick("La carpeta no existe.", "The folder does not exist."),
            ErrorKind::NotRepo => pick(
                "La carpeta aún no está conectada a un repositorio.",
                "The folder is not connected to a repository yet.",
            ),
            ErrorKind::Nested(root) => {
                if es {
                    format!(
                        "Esta carpeta ya está dentro de otro repositorio Git ({}). Sincroniza esa carpeta o elige otra.",
                        root.display()
                    )
                } else {
                    format!(
                        "This folder is already inside another Git repository ({}). Sync that folder or choose another one.",
                        root.display()
                    )
                }
            }
            ErrorKind::NestedBelow(p) => {
                if es {
                    format!(
                        "Esta carpeta contiene otro repositorio Git ({}). Sincroniza esa subcarpeta por separado o elige otra.",
                        p.display()
                    )
                } else {
                    format!(
                        "This folder contains another Git repository ({}). Sync that subfolder on its own or choose another one.",
                        p.display()
                    )
                }
            }
            ErrorKind::NoRemote => pick(
                "La carpeta no tiene repositorio remoto. Crea uno nuevo o conecta uno existente.",
                "The folder has no remote repository. Create a new one or connect an existing one.",
            ),
            ErrorKind::RemoteExists(url) => {
                if es {
                    format!("La carpeta ya está conectada a {url}. Desconéctala primero.")
                } else {
                    format!("The folder is already connected to {url}. Disconnect it first.")
                }
            }
            ErrorKind::Detached => pick(
                "El repositorio no está en ninguna rama (HEAD separado). Ábrelo con Git y cambia a una rama.",
                "The repository is not on a branch (detached HEAD). Open it with Git and switch to a branch.",
            ),
            ErrorKind::InProgress => pick(
                "Hay una fusión o un rebase a medias en esta carpeta. Termínalo o cancélalo con Git (git merge --abort / git rebase --abort).",
                "A merge or rebase is in progress in this folder. Finish or cancel it with Git (git merge --abort / git rebase --abort).",
            ),
            ErrorKind::Busy => pick(
                "Ya se está sincronizando esta carpeta.",
                "This folder is already syncing.",
            ),
            ErrorKind::Auth => pick(
                "GitHub rechazó el acceso. Ejecuta `gh auth login` o revisa tu token y sus permisos.",
                "GitHub denied access. Run `gh auth login` or check your token and its permissions.",
            ),
            ErrorKind::Offline => pick(
                "Sin conexión con el servidor. Se reintentará más tarde.",
                "Cannot reach the server. It will retry later.",
            ),
            ErrorKind::Timeout => pick(
                "La operación tardó demasiado. Se reintentará más tarde.",
                "The operation took too long. It will retry later.",
            ),
            ErrorKind::RepoNotFound => pick(
                "No se encontró el repositorio (o tu cuenta no tiene acceso).",
                "The repository was not found (or your account has no access).",
            ),
            ErrorKind::NameTaken => pick(
                "Ya tienes un repositorio con ese nombre. Elige otro.",
                "You already have a repository with that name. Choose another one.",
            ),
            ErrorKind::BadRemote => pick(
                "Escribe una URL de repositorio o usuario/repositorio.",
                "Enter a repository URL or owner/repository.",
            ),
            ErrorKind::BadToken => pick(
                "GitHub rechazó el token. Revisa que sea válido y tenga permiso de contenido (lectura y escritura) y administración.",
                "GitHub rejected the token. Check that it is valid and has contents (read and write) and administration permissions.",
            ),
            ErrorKind::BadName => pick(
                "Nombre de repositorio no válido: usa letras, números, guiones, puntos o guiones bajos.",
                "Invalid repository name: use letters, numbers, hyphens, dots or underscores.",
            ),
            ErrorKind::TargetNotEmpty(p) => {
                if es {
                    format!(
                        "Ya existe una carpeta con contenido en {}. Elige otro nombre u otra ubicación.",
                        p.display()
                    )
                } else {
                    format!(
                        "A folder with content already exists at {}. Choose another name or location.",
                        p.display()
                    )
                }
            }
            ErrorKind::BadFolderName => pick(
                "Nombre de carpeta no válido: no uses / \\ : * ? \" < > | ni lo dejes vacío.",
                "Invalid folder name: do not use / \\ : * ? \" < > | or leave it empty.",
            ),
            ErrorKind::Cancelled => pick("Operación cancelada.", "Operation cancelled."),
            ErrorKind::Other => {
                let last = self
                    .detail
                    .lines()
                    .rev()
                    .map(str::trim)
                    .find(|l| !l.is_empty())
                    .unwrap_or("")
                    .trim_start_matches("fatal: ")
                    .trim_start_matches("error: ");
                let base = pick("Git falló", "Git failed");
                if last.is_empty() {
                    format!("{base}.")
                } else {
                    format!("{base}: {last}")
                }
            }
        }
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message(lang()))
    }
}

impl std::error::Error for Error {}

/// Maps git / ssh / HTTP stderr text to a kind (git runs with `LC_ALL=C`, so messages are English).
pub fn classify(stderr: &str) -> ErrorKind {
    let s = stderr.to_ascii_lowercase();
    let any = |pats: &[&str]| pats.iter().any(|p| s.contains(p));
    if any(&[
        "could not resolve host",
        "could not resolve hostname",
        "failed to connect",
        "couldn't connect to server",
        "network is unreachable",
        "connection timed out",
        "operation timed out",
        "connection refused",
        "no route to host",
        "temporary failure in name resolution",
        "unable to access",
    ]) && !any(&["403", "401", "404", "authentication"])
    {
        return ErrorKind::Offline;
    }
    if any(&[
        "repository not found",
        "does not appear to be a git repository",
        "returned error: 404",
    ]) && !any(&["permission denied"])
    {
        return ErrorKind::RepoNotFound;
    }
    if any(&[
        "authentication failed",
        "could not read username",
        "could not read password",
        "terminal prompts disabled",
        "permission denied",
        "invalid username or password",
        "the requested url returned error: 403",
        "the requested url returned error: 401",
        "http 401",
        "http 403",
        "bad credentials",
        "write access to repository not granted",
    ]) {
        return ErrorKind::Auth;
    }
    ErrorKind::Other
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classify_common_messages() {
        assert_eq!(
            classify("fatal: unable to access 'https://github.com/a/b.git/': Could not resolve host: github.com"),
            ErrorKind::Offline
        );
        assert_eq!(
            classify("remote: Invalid username or password.\nfatal: Authentication failed for 'https://github.com/a/b.git/'"),
            ErrorKind::Auth
        );
        assert_eq!(
            classify("fatal: could not read Username for 'https://github.com': terminal prompts disabled"),
            ErrorKind::Auth
        );
        assert_eq!(
            classify("git@github.com: Permission denied (publickey).\nfatal: Could not read from remote repository."),
            ErrorKind::Auth
        );
        assert_eq!(
            classify("remote: Repository not found.\nfatal: repository 'https://github.com/a/b.git/' not found"),
            ErrorKind::RepoNotFound
        );
        assert_eq!(
            classify("fatal: unable to access 'https://github.com/a/b.git/': The requested URL returned error: 403"),
            ErrorKind::Auth
        );
        assert_eq!(classify("fatal: something odd"), ErrorKind::Other);
    }

    #[test]
    fn messages_are_localized() {
        let e = Error::new(ErrorKind::Offline, "");
        assert!(e.message(Lang::Es).starts_with("Sin conexión"));
        assert!(e.message(Lang::En).starts_with("Cannot reach"));
        let e = Error::new(ErrorKind::Other, "hint: x\nfatal: bad thing\n");
        assert_eq!(e.message(Lang::En), "Git failed: bad thing");
        assert!(Error::new(ErrorKind::GhMissing, "")
            .message(Lang::Es)
            .contains("gh auth login"));
    }
}
