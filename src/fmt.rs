/// Format Vyom source code with consistent 4-space indentation and clean spacing.
pub fn format_source(src: &str) -> String {
    let mut out = Vec::new();
    let mut indent: usize = 0;

    for raw_line in src.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            if out.last().map(|s: &String| !s.is_empty()).unwrap_or(false) {
                out.push(String::new());
            }
            continue;
        }

        // Decrease indent before closing brace lines
        if trimmed.starts_with('}') {
            indent = indent.saturating_sub(1);
        }

        let spaces = "    ".repeat(indent);
        out.push(format!("{}{}", spaces, trimmed));

        // Count net brace delta outside strings and line comments
        let mut in_single = false;
        let mut in_double = false;
        let chars: Vec<char> = trimmed.chars().collect();
        let mut i = 0usize;
        let mut open_delta: i32 = 0;
        while i < chars.len() {
            let ch = chars[i];
            if ch == '\\' && (in_single || in_double) {
                i += 2;
                continue;
            }
            if ch == '\'' && !in_double {
                in_single = !in_single;
            } else if ch == '"' && !in_single {
                in_double = !in_double;
            } else if !in_single && !in_double {
                if ch == '/' && i + 1 < chars.len() && chars[i + 1] == '/' {
                    break;
                }
                if ch == '{' {
                    open_delta += 1;
                } else if ch == '}' && i > 0 {
                    // Leading '}' already adjusted indent above
                    open_delta -= 1;
                }
            }
            i += 1;
        }
        if open_delta > 0 {
            indent += open_delta as usize;
        } else if open_delta < 0 {
            indent = indent.saturating_sub((-open_delta) as usize);
        }
    }

    while out.last().map(|s| s.is_empty()).unwrap_or(false) {
        out.pop();
    }
    let mut res = out.join("\n");
    if !res.is_empty() {
        res.push('\n');
    }
    res
}
