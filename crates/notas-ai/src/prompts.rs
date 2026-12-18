use crate::Action;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    Es,
    En,
}

impl From<&str> for Lang {
    fn from(s: &str) -> Self {
        if s.trim().to_ascii_lowercase().starts_with("en") {
            Lang::En
        } else {
            Lang::Es
        }
    }
}

pub const SYSTEM: &str = "You edit notes written in Obsidian-flavored Markdown.\n\
Rules:\n\
- Keep the note's original language unless you are explicitly asked to translate.\n\
- Preserve Markdown syntax, [[wikilinks]], ![[embeds]], #tags, code blocks and URLs exactly as they are.\n\
- Output ONLY the resulting Markdown: no preamble, no explanations, no closing remarks, \
and do not wrap the whole answer in a code fence.";

pub fn instruction(action: &Action) -> String {
    match action {
        Action::Improve => "Rewrite the note so it is clearer and better organized. Keep the same meaning and the same language.".into(),
        Action::Fix => "Fix only spelling, grammar and punctuation. Make minimal changes; do not rephrase or restructure.".into(),
        Action::Summarize => "Write a concise summary of the note as a short bulleted Markdown list, in the note's language.".into(),
        Action::Tasks => "Extract the actionable items from the note as a Markdown task list, one per line, each starting with `- [ ] `. Output only the tasks, in the note's language.".into(),
        Action::Format => "Tidy the note into well-structured Markdown (headings, lists, code blocks where appropriate) without changing its content or wording.".into(),
        Action::Translate(target) => {
            let t = target.trim();
            if t.is_empty() {
                "Translate the note to English if it is mainly written in Spanish; otherwise translate it to Spanish. Keep the Markdown structure.".into()
            } else {
                format!("Translate the note to {t}. Keep the Markdown structure.")
            }
        }
        Action::Continue => "Continue writing the note naturally from exactly where it ends, in the same language and style. Output only the continuation, not the original text.".into(),
        Action::TitleTags => "Suggest a short title (max 80 characters, no trailing period) and up to 5 tags for the note, in the note's language. Answer ONLY with JSON of the form {\"title\": \"...\", \"tags\": [\"...\"]} and nothing else.".into(),
        Action::Ask(q) => format!("Apply the following instruction to the note:\n{}", q.trim()),
    }
}

pub fn build_user_message(action: &Action, text: &str) -> String {
    format!("{}\n\n<note>\n{}\n</note>", instruction(action), text)
}

pub fn msg(l: Lang, key: &str) -> &'static str {
    let (es, en) = match key {
        "off" => ("IA desactivada", "AI disabled"),
        "empty" => ("La nota está vacía", "The note is empty"),
        "too_long" => (
            "La nota es demasiado larga para la IA (máx. {n} caracteres)",
            "The note is too long for AI (max {n} characters)",
        ),
        "need_instruction" => ("Escribe una instrucción", "Type an instruction"),
        "no_key" => ("No hay API key configurada", "No API key configured"),
        "auth" => ("API key inválida", "Invalid API key"),
        "permission" => (
            "La API key no tiene permiso para este modelo",
            "The API key has no permission for this model",
        ),
        "not_found" => ("Modelo no encontrado", "Model not found"),
        "rate_limit" => (
            "Límite de uso alcanzado; intenta en un momento",
            "Rate limit reached; try again in a moment",
        ),
        "overloaded" => (
            "La API de Claude está saturada; intenta en un momento",
            "The Claude API is overloaded; try again in a moment",
        ),
        "status" => (
            "Error de la API ({code}): {msg}",
            "API error ({code}): {msg}",
        ),
        "network" => (
            "Sin conexión con la API de Claude",
            "No connection to the Claude API",
        ),
        "refusal" => ("Claude rechazó la solicitud", "Claude refused the request"),
        "empty_response" => ("Respuesta vacía de la IA", "Empty AI response"),
        "bad_json" => (
            "No se pudo interpretar la respuesta de la IA",
            "Could not parse the AI response",
        ),
        "cli_missing" => (
            "No se encontró Claude Code (instálalo e inicia sesión con 'claude')",
            "Claude Code not found (install it and log in with 'claude')",
        ),
        "cli_timeout" => (
            "Claude Code tardó demasiado en responder",
            "Claude Code took too long to answer",
        ),
        "cli_error" => ("Claude Code falló: {msg}", "Claude Code failed: {msg}"),
        "keyring" => (
            "No se pudo acceder al almacén seguro de claves: {msg}",
            "Could not access the secure key store: {msg}",
        ),
        _ => ("Error", "Error"),
    };
    match l {
        Lang::Es => es,
        Lang::En => en,
    }
}

pub fn msg_with(l: Lang, key: &str, pairs: &[(&str, &str)]) -> String {
    let mut s = msg(l, key).to_string();
    for (k, v) in pairs {
        s = s.replace(&format!("{{{k}}}"), v);
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn user_message_wraps_note() {
        let m = build_user_message(&Action::Fix, "hola");
        assert!(m.starts_with("Fix only spelling"));
        assert!(m.ends_with("<note>\nhola\n</note>"));
    }

    #[test]
    fn ask_and_translate_prompts() {
        assert!(instruction(&Action::Ask("  hazlo corto ".into())).ends_with("\nhazlo corto"));
        assert!(instruction(&Action::Translate("French".into())).contains("to French"));
        assert!(instruction(&Action::Translate("".into())).contains("Spanish"));
    }

    #[test]
    fn title_tags_prompt_mentions_json() {
        assert!(instruction(&Action::TitleTags).contains("\"tags\""));
    }

    #[test]
    fn lang_parsing() {
        assert_eq!(Lang::from("en"), Lang::En);
        assert_eq!(Lang::from("EN-us"), Lang::En);
        assert_eq!(Lang::from("es"), Lang::Es);
        assert_eq!(Lang::from("xx"), Lang::Es);
        assert!(msg(Lang::En, "refusal").contains("refused"));
        assert_eq!(
            msg_with(Lang::Es, "status", &[("code", "500"), ("msg", "x")]),
            "Error de la API (500): x"
        );
    }
}
