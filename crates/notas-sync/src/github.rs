//! GitHub: the GitHub CLI (`gh`) when installed and logged in, else a fine-grained token kept in
//! the OS keyring and used through the REST API. The token never goes into argv or a remote URL:
//! git gets it through `GIT_CONFIG_*` environment variables only.

use std::io::Read;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use base64::Engine;
use serde::{Deserialize, Serialize};

use crate::error::{Error, ErrorKind, Result};
use crate::process::{self, gh_path, run};

const SERVICE: &str = "notas-app";
const USER: &str = "github-token";
const API: &str = "https://api.github.com";

/// A repository of the user's account.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemoteRepo {
    /// `owner/name`.
    pub name_with_owner: String,
    /// Private repository.
    pub private: bool,
    /// Last update (ISO 8601).
    pub updated_at: String,
}

fn gh_out(args: &[&str], timeout: Duration) -> Result<process::Out> {
    let exe = gh_path().ok_or_else(|| Error::new(ErrorKind::GhMissing, "gh not found"))?;
    run(exe, args, None, &[], timeout).map_err(|e| match e.kind {
        ErrorKind::GitMissing => Error::new(ErrorKind::GhMissing, e.detail),
        _ => e,
    })
}

/// GitHub CLI installed and logged in to github.com (checked locally, works offline; the answer
/// is cached for a minute).
pub fn gh_available() -> bool {
    if let Some((at, v)) = *GH_CACHE.lock().unwrap_or_else(|e| e.into_inner()) {
        if at.elapsed() < Duration::from_secs(60) {
            return v;
        }
    }
    let v = gh_out(
        &["auth", "token", "--hostname", "github.com"],
        Duration::from_secs(15),
    )
    .is_ok_and(|o| o.ok && !o.stdout.is_empty());
    *GH_CACHE.lock().unwrap_or_else(|e| e.into_inner()) = Some((Instant::now(), v));
    v
}

static GH_CACHE: Mutex<Option<(Instant, bool)>> = Mutex::new(None);

/// Forgets the cached [`gh_available`] answer (after the user logs in or out).
pub fn forget_gh_cache() {
    *GH_CACHE.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// GitHub user of the CLI login, if any.
pub fn gh_user() -> Option<String> {
    if !gh_available() {
        return None;
    }
    let local = gh_out(
        &["config", "get", "-h", "github.com", "user"],
        Duration::from_secs(15),
    )
    .ok()
    .filter(|o| o.ok)
    .map(|o| o.text())
    .filter(|s| !s.is_empty());
    local.or_else(|| {
        gh_out(&["api", "user", "--jq", ".login"], Duration::from_secs(20))
            .ok()
            .filter(|o| o.ok)
            .map(|o| o.text())
            .filter(|s| !s.is_empty())
    })
}

fn entry() -> std::result::Result<keyring::Entry, keyring::Error> {
    keyring::Entry::new(SERVICE, USER)
}

fn kerr(e: keyring::Error) -> Error {
    Error::new(ErrorKind::Other, format!("keyring: {e}"))
}

pub(crate) fn token() -> Option<String> {
    entry()
        .ok()?
        .get_password()
        .ok()
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
}

/// A GitHub token is stored in the keyring.
pub fn has_github_token() -> bool {
    token().is_some()
}

/// Checks the token against GitHub (returns its login) and stores it in the keyring.
pub fn set_github_token(tok: &str) -> Result<String> {
    let tok = tok.trim();
    if tok.is_empty() {
        delete_github_token()?;
        return Err(Error::new(ErrorKind::BadToken, "empty"));
    }
    let login = api_user(tok)?;
    entry().map_err(kerr)?.set_password(tok).map_err(kerr)?;
    Ok(login)
}

/// Removes the stored token (no error if there is none).
pub fn delete_github_token() -> Result<()> {
    match entry().map_err(kerr)?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(kerr(e)),
    }
}

/// Login of the stored token (network call).
pub fn token_user() -> Option<String> {
    api_user(&token()?).ok()
}

fn agent() -> Result<ureq::Agent> {
    let tls = native_tls::TlsConnector::new()
        .map_err(|e| Error::new(ErrorKind::Offline, e.to_string()))?;
    Ok(ureq::AgentBuilder::new()
        .tls_connector(Arc::new(tls))
        .timeout(Duration::from_secs(30))
        .build())
}

fn http_error(code: u16, body: &str) -> Error {
    let kind = match code {
        401 => ErrorKind::BadToken,
        403 => ErrorKind::Auth,
        404 => ErrorKind::RepoNotFound,
        422 if body.contains("already exists") => ErrorKind::NameTaken,
        _ => ErrorKind::Other,
    };
    Error::new(kind, format!("HTTP {code}: {body}"))
}

fn api(method: &str, path: &str, tok: &str, body: Option<serde_json::Value>) -> Result<String> {
    let req = agent()?
        .request(method, &format!("{API}{path}"))
        .set("Authorization", &format!("Bearer {tok}"))
        .set("Accept", "application/vnd.github+json")
        .set("X-GitHub-Api-Version", "2022-11-28")
        .set("User-Agent", "notas-app");
    let res = match body {
        Some(b) => req
            .set("Content-Type", "application/json")
            .send_string(&b.to_string()),
        None => req.call(),
    };
    match res {
        Ok(r) => {
            let mut s = String::new();
            r.into_reader()
                .take(4 * 1024 * 1024)
                .read_to_string(&mut s)
                .map_err(|e| Error::new(ErrorKind::Offline, e.to_string()))?;
            Ok(s)
        }
        Err(ureq::Error::Status(code, r)) => {
            let mut s = String::new();
            let _ = r.into_reader().take(64 * 1024).read_to_string(&mut s);
            Err(http_error(code, &s))
        }
        Err(e) => Err(Error::new(ErrorKind::Offline, e.to_string())),
    }
}

fn api_user(tok: &str) -> Result<String> {
    let s = api("GET", "/user", tok, None)?;
    let v: serde_json::Value =
        serde_json::from_str(&s).map_err(|e| Error::new(ErrorKind::Other, e.to_string()))?;
    v["login"]
        .as_str()
        .map(str::to_string)
        .ok_or_else(|| Error::new(ErrorKind::BadToken, s))
}

/// Repositories of the account (newest first): `gh repo list`, else the REST API with the token.
pub fn repo_list(limit: u32) -> Result<Vec<RemoteRepo>> {
    if gh_available() {
        let lim = limit.to_string();
        let out = gh_out(
            &[
                "repo",
                "list",
                "--limit",
                &lim,
                "--json",
                "nameWithOwner,isPrivate,updatedAt",
            ],
            process::NETWORK,
        )?;
        if !out.ok {
            return Err(Error::new(crate::error::classify(&out.stderr), out.stderr));
        }
        return parse_gh_list(&out.text());
    }
    let tok = token().ok_or_else(|| Error::new(ErrorKind::GhMissing, ""))?;
    let s = api(
        "GET",
        &format!(
            "/user/repos?per_page={}&sort=updated&affiliation=owner,collaborator,organization_member",
            limit.min(100)
        ),
        &tok,
        None,
    )?;
    let v: serde_json::Value =
        serde_json::from_str(&s).map_err(|e| Error::new(ErrorKind::Other, e.to_string()))?;
    Ok(v.as_array()
        .map(|a| {
            a.iter()
                .filter_map(|r| {
                    Some(RemoteRepo {
                        name_with_owner: r["full_name"].as_str()?.to_string(),
                        private: r["private"].as_bool().unwrap_or(true),
                        updated_at: r["updated_at"].as_str().unwrap_or("").to_string(),
                    })
                })
                .collect()
        })
        .unwrap_or_default())
}

pub(crate) fn parse_gh_list(json: &str) -> Result<Vec<RemoteRepo>> {
    let v: serde_json::Value =
        serde_json::from_str(json).map_err(|e| Error::new(ErrorKind::Other, e.to_string()))?;
    Ok(v.as_array()
        .map(|a| {
            a.iter()
                .filter_map(|r| {
                    Some(RemoteRepo {
                        name_with_owner: r["nameWithOwner"].as_str()?.to_string(),
                        private: r["isPrivate"].as_bool().unwrap_or(true),
                        updated_at: r["updatedAt"].as_str().unwrap_or("").to_string(),
                    })
                })
                .collect()
        })
        .unwrap_or_default())
}

/// How git authenticates to github.com right now (environment for git; empty = git's own setup).
pub(crate) fn auth_env() -> Vec<(String, String)> {
    let mut cfg: Vec<(String, String)> = Vec::new();
    if let (true, Some(gh)) = (gh_available(), gh_path()) {
        // Same as `gh auth setup-git`, only for our processes.
        let gh = gh.to_string_lossy().replace('\\', "/");
        cfg.push(("credential.https://github.com.helper".into(), String::new()));
        cfg.push((
            "credential.https://github.com.helper".into(),
            format!("!'{gh}' auth git-credential"),
        ));
    } else if let Some(tok) = token() {
        let basic =
            base64::engine::general_purpose::STANDARD.encode(format!("x-access-token:{tok}"));
        cfg.push((
            "http.https://github.com/.extraheader".into(),
            format!("AUTHORIZATION: basic {basic}"),
        ));
    }
    config_env(&cfg)
}

/// `GIT_CONFIG_COUNT` / `GIT_CONFIG_KEY_n` / `GIT_CONFIG_VALUE_n` for `pairs`.
pub(crate) fn config_env(pairs: &[(String, String)]) -> Vec<(String, String)> {
    if pairs.is_empty() {
        return Vec::new();
    }
    let mut env = vec![("GIT_CONFIG_COUNT".to_string(), pairs.len().to_string())];
    for (i, (k, v)) in pairs.iter().enumerate() {
        env.push((format!("GIT_CONFIG_KEY_{i}"), k.clone()));
        env.push((format!("GIT_CONFIG_VALUE_{i}"), v.clone()));
    }
    env
}

/// Created repository: web URL and clone URL.
pub(crate) struct Created {
    pub web: String,
    pub clone: String,
}

/// `gh repo create <name> --private|--public --source <folder> --remote origin --push`.
/// Returns the web URL when gh printed it.
pub(crate) fn create_with_gh(
    folder: &Path,
    name: &str,
    private: bool,
    description: &str,
) -> Result<Option<String>> {
    let vis = if private { "--private" } else { "--public" };
    let src = folder.to_string_lossy().into_owned();
    let mut args = vec![
        "repo", "create", name, vis, "--source", &src, "--remote", "origin", "--push",
    ];
    if !description.trim().is_empty() {
        args.push("--description");
        args.push(description.trim());
    }
    let exe = gh_path().ok_or_else(|| Error::new(ErrorKind::GhMissing, "gh not found"))?;
    let out = run(exe, &args, Some(folder), &[], process::NETWORK).map_err(|e| match e.kind {
        ErrorKind::GitMissing => Error::new(ErrorKind::GhMissing, e.detail),
        _ => e,
    })?;
    if !out.ok {
        let kind = if out.stderr.contains("already exists") {
            ErrorKind::NameTaken
        } else {
            crate::error::classify(&out.stderr)
        };
        return Err(Error::new(kind, out.stderr));
    }
    let all = format!("{}\n{}", out.text(), out.stderr);
    Ok(all
        .split_whitespace()
        .find(|w| w.starts_with("https://github.com/"))
        .map(|w| w.trim_end_matches(['.', '/']).to_string()))
}

/// Creates the repository with the REST API and the stored token.
pub(crate) fn create_with_token(name: &str, private: bool, description: &str) -> Result<Created> {
    let tok = token().ok_or_else(|| Error::new(ErrorKind::GhMissing, ""))?;
    let body = serde_json::json!({
        "name": name,
        "private": private,
        "description": description.trim(),
        "auto_init": false,
    });
    let s = api("POST", "/user/repos", &tok, Some(body))?;
    let v: serde_json::Value =
        serde_json::from_str(&s).map_err(|e| Error::new(ErrorKind::Other, e.to_string()))?;
    match (v["html_url"].as_str(), v["clone_url"].as_str()) {
        (Some(w), Some(c)) => Ok(Created {
            web: w.to_string(),
            clone: c.to_string(),
        }),
        _ => Err(Error::new(ErrorKind::Other, s)),
    }
}

/// Valid GitHub repository name (what `gh` / the API would accept, roughly).
pub fn valid_repo_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 100
        && name != "."
        && name != ".."
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

/// Suggested repository name for a folder: ASCII, spaces → `-`.
pub fn suggest_repo_name(folder: &Path) -> String {
    let raw = folder
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut out = String::new();
    for c in notas_core::fold(&raw).chars() {
        if c.is_ascii_alphanumeric() || matches!(c, '_' | '.') {
            out.push(c);
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    let out = out.trim_matches(|c| c == '-' || c == '.').to_string();
    if out.is_empty() {
        "notas".to_string()
    } else {
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert_eq!(
            suggest_repo_name(Path::new("/x/Mis Notas Ñandú")),
            "mis-notas-nandu"
        );
        assert_eq!(suggest_repo_name(Path::new("/x/???")), "notas");
        assert!(valid_repo_name("notas-app_2.0"));
        assert!(!valid_repo_name("mis notas"));
        assert!(!valid_repo_name(""));
    }

    #[test]
    fn gh_list_parses() {
        let l = parse_gh_list(
            r#"[{"isPrivate":true,"nameWithOwner":"a/b","updatedAt":"2026-01-01T00:00:00Z"},{"nameWithOwner":"a/c","isPrivate":false,"updatedAt":""}]"#,
        )
        .unwrap();
        assert_eq!(l.len(), 2);
        assert!(l[0].private && !l[1].private);
        assert_eq!(l[1].name_with_owner, "a/c");
    }

    #[test]
    fn config_env_shape() {
        let e = config_env(&[("http.x".into(), "v".into())]);
        assert_eq!(e[0], ("GIT_CONFIG_COUNT".into(), "1".into()));
        assert_eq!(e[1], ("GIT_CONFIG_KEY_0".into(), "http.x".into()));
        assert_eq!(e[2], ("GIT_CONFIG_VALUE_0".into(), "v".into()));
        assert!(config_env(&[]).is_empty());
    }
}
