//! notas-ai: AI actions for notes via the Claude Code CLI or the Anthropic Messages API.
//!
//! Blocking API. The API key lives in the OS keyring, never in config files.

mod api;
mod cli;
mod keys;
mod parse;
mod prompts;

use std::fmt;

pub use cli::{claude_code_available, find_claude, find_claude_with};
pub use keys::{delete_api_key, has_api_key, set_api_key};
pub use parse::{parse_title_tags, TitleTags};

pub const MODEL_OPUS: &str = "claude-opus-5-5";
pub const MODEL_SONNET: &str = "claude-sonnet-5-5";
pub const MODEL_HAIKU: &str = "claude-haiku-5-5";
pub const DEFAULT_MODEL: &str = MODEL_OPUS;
/// Maximum accepted note length in characters.
pub const MAX_CHARS: usize = 100_000;

/// Error carrying a user-facing (localized) message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error(pub String);

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for Error {}

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Provider {
    Off,
    ClaudeCode,
    Api { model: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Improve,
    Fix,
    Summarize,
    Tasks,
    Format,
    /// Target language (e.g. "English", "es"). Empty = English<->Spanish auto.
    Translate(String),
    Continue,
    /// Result is a JSON string `{"title": "...", "tags": ["..."]}`.
    TitleTags,
    /// Free instruction applied to the note.
    Ask(String),
}

/// Run an AI action on `text`. `lang` ("es" / "en") selects the error-message language.
pub fn run(provider: &Provider, action: &Action, text: &str, lang: &str) -> Result<String> {
    let l = prompts::Lang::from(lang);
    if matches!(provider, Provider::Off) {
        return Err(Error(prompts::msg(l, "off").into()));
    }
    if text.trim().is_empty() {
        return Err(Error(prompts::msg(l, "empty").into()));
    }
    if text.chars().count() > MAX_CHARS {
        return Err(Error(
            prompts::msg(l, "too_long").replace("{n}", &MAX_CHARS.to_string()),
        ));
    }
    if let Action::Ask(q) = action {
        if q.trim().is_empty() {
            return Err(Error(prompts::msg(l, "need_instruction").into()));
        }
    }
    let user = prompts::build_user_message(action, text);
    let out = call(provider, &user, l, api::MAX_TOKENS)?;
    let out = parse::strip_fence(&out);
    if matches!(action, Action::TitleTags) {
        let tt = parse::parse_title_tags(&out)
            .filter(|t| !t.title.is_empty())
            .ok_or_else(|| Error(prompts::msg(l, "bad_json").into()))?;
        return Ok(tt.to_json());
    }
    if out.trim().is_empty() {
        return Err(Error(prompts::msg(l, "empty_response").into()));
    }
    Ok(out)
}

/// Connectivity/credentials check with a tiny prompt. Returns a short message on success.
pub fn test(provider: &Provider) -> Result<String> {
    let l = prompts::Lang::Es;
    if matches!(provider, Provider::Off) {
        return Err(Error(prompts::msg(l, "off").into()));
    }
    let out = call(provider, "Responde solo: ok", l, 64)?;
    if out.trim().is_empty() {
        return Err(Error(prompts::msg(l, "empty_response").into()));
    }
    Ok(out.trim().to_string())
}

fn call(provider: &Provider, user: &str, l: prompts::Lang, max_tokens: u32) -> Result<String> {
    match provider {
        Provider::Off => Err(Error(prompts::msg(l, "off").into())),
        Provider::ClaudeCode => cli::run_cli(user, l),
        Provider::Api { model } => api::call_api(model, user, l, max_tokens),
    }
}
