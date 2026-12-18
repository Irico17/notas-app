use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TitleTags {
    pub title: String,
    pub tags: Vec<String>,
}

impl TitleTags {
    pub fn to_json(&self) -> String {
        serde_json::json!({ "title": self.title, "tags": self.tags }).to_string()
    }
}

/// Remove a single ``` fence wrapping the whole answer.
pub fn strip_fence(text: &str) -> String {
    let t = text.trim();
    if let Some(rest) = t.strip_prefix("```") {
        if let Some(body) = rest.strip_suffix("```") {
            // first line is the (optional) language tag
            if let Some(nl) = body.find('\n') {
                let lang = &body[..nl];
                if lang
                    .trim()
                    .chars()
                    .all(|c| c.is_alphanumeric() || c == '-' || c == '_')
                {
                    return body[nl + 1..]
                        .trim_matches(|c| c == '\r' || c == '\n')
                        .to_string();
                }
            }
        }
    }
    t.to_string()
}

fn normalize_tag(t: &str) -> String {
    let t = t.trim().trim_start_matches('#').trim().to_lowercase();
    let t = t.split_whitespace().collect::<Vec<_>>().join("-");
    t.trim_matches(|c| c == '-' || c == ',').to_string()
}

/// First balanced `{...}` object at the start of `t`.
fn first_object(t: &str) -> Option<&str> {
    let (mut depth, mut in_str, mut esc) = (0i32, false, false);
    for (i, c) in t.char_indices() {
        if in_str {
            if esc {
                esc = false;
            } else if c == '\\' {
                esc = true;
            } else if c == '"' {
                in_str = false;
            }
        } else if c == '"' {
            in_str = true;
        } else if c == '{' {
            depth += 1;
        } else if c == '}' {
            depth -= 1;
            if depth == 0 {
                return Some(&t[..=i]);
            }
        }
    }
    None
}

/// Tolerant extraction of `{"title": ..., "tags": [...]}`.
pub fn parse_title_tags(text: &str) -> Option<TitleTags> {
    let t = strip_fence(text);
    let ini = t.find('{')?;
    let fin = t.rfind('}')?;
    if fin <= ini {
        return None;
    }
    let mut data: Option<Value> = None;
    let cands = [Some(&t[ini..=fin]), first_object(&t[ini..])];
    for c in cands.into_iter().flatten() {
        if let Ok(v) = serde_json::from_str::<Value>(c) {
            data = Some(v);
            break;
        }
    }
    let obj = data?;
    let obj = obj.as_object()?;
    let raw = obj.get("title").and_then(|v| v.as_str()).unwrap_or("");
    let mut title: String = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    title = title
        .chars()
        .take(80)
        .collect::<String>()
        .trim_end()
        .to_string();
    while title.ends_with('.') {
        title.pop();
        title = title.trim_end().to_string();
    }
    let raw_tags: Vec<String> = match obj.get("tags") {
        Some(Value::Array(a)) => a
            .iter()
            .map(|x| match x {
                Value::String(s) => s.clone(),
                other => other.to_string(),
            })
            .collect(),
        Some(Value::String(s)) => s
            .split(|c: char| c == ',' || c.is_whitespace())
            .filter(|p| !p.is_empty())
            .map(String::from)
            .collect(),
        _ => vec![],
    };
    let mut tags: Vec<String> = Vec::new();
    for r in raw_tags {
        let tg = normalize_tag(&r);
        if !tg.is_empty() && !tags.contains(&tg) {
            tags.push(tg);
        }
    }
    tags.truncate(5);
    Some(TitleTags { title, tags })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_fence() {
        assert_eq!(strip_fence("```markdown\n# Hi\n- a\n```"), "# Hi\n- a");
        assert_eq!(strip_fence("```\nx\n```"), "x");
        assert_eq!(strip_fence("  plain "), "plain");
        assert_eq!(strip_fence("```rust fn```"), "```rust fn```");
    }

    #[test]
    fn parses_plain_json() {
        let r = parse_title_tags(
            r##"{"title": "Mi nota.", "tags": ["#Idea", "Trabajo Duro", "idea"]}"##,
        )
        .unwrap();
        assert_eq!(r.title, "Mi nota");
        assert_eq!(r.tags, vec!["idea", "trabajo-duro"]);
    }

    #[test]
    fn parses_fenced_and_noisy() {
        let r =
            parse_title_tags("Aquí:\n```json\n{\"title\":\"A\",\"tags\":\"x, y z\"}\n```").unwrap();
        assert_eq!(r.title, "A");
        assert_eq!(r.tags, vec!["x", "y", "z"]);
        let r2 = parse_title_tags("{\"title\":\"B\",\"tags\":[]} trailing {oops}").unwrap();
        assert_eq!(r2.title, "B");
    }

    #[test]
    fn limits_tags_and_title() {
        let long = "x".repeat(120);
        let j = format!(
            "{{\"title\":\"{long}\",\"tags\":[\"a\",\"b\",\"c\",\"d\",\"e\",\"f\",\"g\"]}}"
        );
        let r = parse_title_tags(&j).unwrap();
        assert_eq!(r.title.chars().count(), 80);
        assert_eq!(r.tags.len(), 5);
    }

    #[test]
    fn rejects_garbage() {
        assert!(parse_title_tags("no json").is_none());
        assert!(parse_title_tags("[1,2]").is_none());
        assert!(parse_title_tags("} {").is_none());
    }

    #[test]
    fn to_json_roundtrip() {
        let t = TitleTags {
            title: "T".into(),
            tags: vec!["a".into()],
        };
        assert_eq!(parse_title_tags(&t.to_json()).unwrap(), t);
    }
}
