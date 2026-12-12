/// Format Vyom source code with consistent 4-space indentation and clean spacing.
pub fn format_source(src: &str) -> String {
    let mut out = Vec::new();
    let mut indent: usize = 0;
    let mut in_single = false;
    let mut in_double = false;
    let mut in_block_comment = false;

    for raw_line in src.lines() {
        let was_in_string = in_single || in_double;
        let trimmed = raw_line.trim();
        if !was_in_string && trimmed.is_empty() {
            if out.last().map(|s: &String| !s.is_empty()).unwrap_or(false) {
                out.push(String::new());
            }
            continue;
        }

        if was_in_string {
            out.push(raw_line.to_string());
        } else {
            // Decrease indent before closing brace lines
            if !in_block_comment && trimmed.starts_with('}') {
                indent = indent.saturating_sub(1);
            }
            let spaces = "    ".repeat(indent);
            out.push(format!("{}{}", spaces, trimmed));
        }

        // Count net brace delta outside strings and comments
        let chars: Vec<char> = if was_in_string {
            raw_line.chars().collect()
        } else {
            trimmed.chars().collect()
        };
        let mut i = 0usize;
        let mut open_delta: i32 = 0;
        while i < chars.len() {
            let ch = chars[i];
            if in_block_comment {
                if ch == '*' && i + 1 < chars.len() && chars[i + 1] == '/' {
                    in_block_comment = false;
                    i += 2;
                    continue;
                }
                i += 1;
                continue;
            }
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
                if ch == '/' && i + 1 < chars.len() && chars[i + 1] == '*' {
                    in_block_comment = true;
                    i += 2;
                    continue;
                }
                if ch == '{' {
                    open_delta += 1;
                } else if ch == '}' && (was_in_string || i > 0) {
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
