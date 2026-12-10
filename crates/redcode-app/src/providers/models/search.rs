//! 1:1 port of `packages/app/src/providers/models/search.ts`.

pub fn normalize_model_search(value: &str) -> String {
    let lower = value.to_lowercase();
    let mut out = String::with_capacity(lower.len());
    let mut prev_space = true;
    for ch in lower.chars() {
        if ch.is_alphanumeric() {
            out.push(ch);
            prev_space = false;
        } else if !prev_space {
            out.push(' ');
            prev_space = true;
        }
    }
    if out.ends_with(' ') {
        out.pop();
    }
    out
}

pub fn compact_model_search(value: &str) -> String {
    normalize_model_search(value).replace(' ', "")
}

pub fn matches_model_search(query: &str, values: &[&str]) -> bool {
    let search = normalize_model_search(query);
    if search.is_empty() {
        return true;
    }
    let compact_search = compact_model_search(query);
    values.iter().any(|value| {
        normalize_model_search(value).contains(&search)
            || compact_model_search(value).contains(&compact_search)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_model_search_cases() {
        assert!(matches_model_search("gpt 5", &["GPT-5.5"]));
        assert!(matches_model_search("gpt-5", &["GPT-5.5"]));
        assert!(matches_model_search("gpt5", &["GPT-5.5"]));
        assert!(matches_model_search("open ai", &["GPT-5.5", "gpt-5.5", "OpenAI"]));
        assert!(matches_model_search("gpt 5", &["GPT-5.5", "gpt-5.5", "OpenAI"]));
        assert!(!matches_model_search("claude", &["GPT-5.5", "gpt-5.5", "OpenAI"]));
    }
}
