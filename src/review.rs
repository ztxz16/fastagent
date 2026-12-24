//! Non-blocking checks on the actual edit. Hints cannot apply changes or grant permissions.
fn fences(text: &str) -> Vec<&str> {
    let mut result = Vec::new();
    let mut open = None;
    let mut offset = 0;
    for line in text.split_inclusive('\n') {
        let body = line.trim_start_matches(' ');
        if line.len() - body.len() <= 3 {
            let marker = body.as_bytes().first().copied().unwrap_or(0);
            if matches!(marker, b'~' | 96) {
                let n = body.as_bytes().iter().take_while(|b| **b == marker).count();
                if let Some((previous, width, begin)) = open {
                    if marker == previous && n >= width && body[n..].trim().is_empty() {
                        result.push(&text[begin..offset]);
                        open = None;
                    }
                } else if n >= 3 {
                    open = Some((marker, n, offset + line.len()))
                }
            }
        }
        offset += line.len();
    }
    if let Some((_, _, begin)) = open {
        result.push(&text[begin..])
    }
    result
}

pub fn markdown_changed(path: &str, before: &str, after: &str) -> bool {
    if !matches!(
        path.rsplit('.')
            .next()
            .unwrap_or("")
            .to_ascii_lowercase()
            .as_str(),
        "md" | "mdx" | "markdown" | "qmd"
    ) {
        return false;
    }
    let old = fences(before);
    !old.is_empty() && old != fences(after)
}

pub fn line_hint(rule: &str, text: &str) -> Option<String> {
    // Match tokens from project guidance against the actual position of the
    // same token in output. A list marker is part of a line's literal prefix.
    if rule.is_empty() {
        return None;
    }
    for line in text.lines().take(300) {
        let rest = line
            .trim_start()
            .strip_prefix("- ")
            .or_else(|| line.trim_start().strip_prefix("* "))
            .or_else(|| line.trim_start().strip_prefix("+ "))
            .unwrap_or(line)
            .trim_start();
        if line == rest {
            continue;
        }
        let token = rest.split_whitespace().next().unwrap_or("");
        if (3..=64).contains(&token.len()) && rule.contains(token) {
            let prefix = &line[..line.len() - rest.len()];
            return Some(format!(
                "\nFormat check: project guidance mentions {token:?}, but the edited line has {prefix:?} BEFORE that token. If a literal line prefix is required, remove the extra characters. Check the exact text before finishing."
            ));
        }
    }
    None
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preserve_fenced_examples() {
        for delimiter in ["~~~", "```", "~~~~"] {
            let old = format!("a\n{delimiter}md\na\n{delimiter}\n");
            assert!(!markdown_changed("a.md", &old, &old.replacen('a', "b", 1)));
            let changed = old.replace('a', "b");
            assert!(markdown_changed("test.MDX", &old, &changed));
            assert!(!markdown_changed("s.py", &old, &changed));
        }
    }
    #[test]
    fn marker_is_not_part_of_a_required_token() {
        let rule = "Release lines start with (api)";
        assert!(line_hint(rule, "- (api) sample").is_some());
        assert!(line_hint(rule, " (api) sample").is_some());
        assert!(line_hint(rule, "(api) sample").is_none());
        assert!(line_hint(rule, "- other sample").is_none());
    }
}
