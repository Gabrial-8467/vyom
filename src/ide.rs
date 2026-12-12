use std::fs;
use std::io::{self, IsTerminal, Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::compiler::Compiler;
use crate::fmt::format_source;
use crate::lexer::Lexer;
use crate::parser::Parser;
use crate::type_checker::TypeChecker;

const KW_FLOW: &[&str] = &[
    "fn", "function", "give", "when", "else", "while", "for", "loop", "to", "step", "break",
    "match", "case", "guard", "is", "try", "catch", "throw", "import",
];
const KW_DECL: &[&str] = &[
    "var", "const", "set", "class", "extends", "implements", "interface", "abstract",
    "static", "public", "private", "protected", "new", "this", "super",
];
const KW_TYPES: &[&str] = &[
    "int", "float", "number", "str", "string", "bool", "boolean", "list", "tuple", "dict", "set",
    "array", "any", "object", "true", "false", "null",
];

pub struct IdeState {
    pub file_path: PathBuf,
    pub lines: Vec<String>,
    pub cursor_row: usize,
    pub cursor_col: usize,
    pub scroll_row: usize,
    pub dirty: bool,
    pub output: Vec<String>,
    pub status_msg: String,
    pub diagnostic: Option<(usize, String)>,
    pub show_files: bool,
    pub files: Vec<PathBuf>,
    pub file_idx: usize,
}

impl IdeState {
    pub fn new(initial_file: Option<&str>) -> Self {
        let mut files = collect_vyom_files(Path::new("."));
        files.sort();

        let file_path = if let Some(p) = initial_file {
            PathBuf::from(p)
        } else if let Some(first) = files.first() {
            first.clone()
        } else {
            PathBuf::from("main.vyom")
        };

        let mut state = Self {
            file_path: file_path.clone(),
            lines: vec![String::new()],
            cursor_row: 0,
            cursor_col: 0,
            scroll_row: 0,
            dirty: false,
            output: vec!["Press Ctrl-R to run | Ctrl-F format | Ctrl-S save | Ctrl-O files | Ctrl-Q quit".to_string()],
            status_msg: "Ready".to_string(),
            diagnostic: None,
            show_files: initial_file.is_none() && !files.is_empty(),
            files,
            file_idx: 0,
        };
        if file_path.exists() {
            state.load_file(&file_path);
        }
        state.refresh_diagnostics();
        state
    }

    pub fn load_file(&mut self, path: &Path) {
        self.file_path = path.to_path_buf();
        match fs::read_to_string(path) {
            Ok(content) => {
                let mut ls: Vec<String> = content.lines().map(|s| s.to_string()).collect();
                if ls.is_empty() {
                    ls.push(String::new());
                }
                self.lines = ls;
                self.cursor_row = 0;
                self.cursor_col = 0;
                self.scroll_row = 0;
                self.dirty = false;
                self.status_msg = format!("Opened {}", path.display());
            }
            Err(e) => {
                self.status_msg = format!("Open failed: {}", e);
            }
        }
        self.refresh_diagnostics();
    }

    pub fn source(&self) -> String {
        let mut s = self.lines.join("\n");
        s.push('\n');
        s
    }

    pub fn save(&mut self) {
        let src = self.source();
        match fs::write(&self.file_path, src) {
            Ok(_) => {
                self.dirty = false;
                self.status_msg = format!("Saved {}", self.file_path.display());
            }
            Err(e) => {
                self.status_msg = format!("Save error: {}", e);
            }
        }
    }

    pub fn format(&mut self) {
        let formatted = format_source(&self.source());
        let mut ls: Vec<String> = formatted.lines().map(|s| s.to_string()).collect();
        if ls.is_empty() {
            ls.push(String::new());
        }
        self.lines = ls;
        self.cursor_row = self.cursor_row.min(self.lines.len() - 1);
        self.cursor_col = self.cursor_col.min(self.lines[self.cursor_row].chars().count());
        self.dirty = true;
        self.status_msg = "Formatted buffer".to_string();
        self.refresh_diagnostics();
    }

    pub fn refresh_diagnostics(&mut self) {
        let src = self.source();
        match Lexer::new(&src).lex() {
            Err(e) => {
                self.diagnostic = Some((extract_line(&e), e));
            }
            Ok(toks) => match Parser::new(toks).parse() {
                Err(e) => {
                    self.diagnostic = Some((extract_line(&e), e));
                }
                Ok(ast) => {
                    let mut tc = TypeChecker::new();
                    if let Some(p) = self.file_path.parent() {
                        if !p.as_os_str().is_empty() {
                            tc.base_dir = p.to_path_buf();
                        }
                    }
                    if let Err(e) = tc.check(&ast) {
                        self.diagnostic = Some((0, e));
                    } else if let Err(e) = Compiler::compile_module(&ast, "<ide>") {
                        self.diagnostic = Some((0, e));
                    } else {
                        self.diagnostic = None;
                    }
                }
            },
        }
    }

    pub fn run_current(&mut self) {
        self.refresh_diagnostics();
        let src = self.source();
        let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("vyom"));
        let mut child = match Command::new(&exe)
            .args(["--stdin", self.file_path.to_str().unwrap_or("<ide>")])
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
        {
            Ok(c) => c,
            Err(e) => {
                self.output = vec![format!("Failed to launch runner: {}", e)];
                return;
            }
        };
        if let Some(stdin) = child.stdin.as_mut() {
            let _ = stdin.write_all(src.as_bytes());
        }
        match child.wait_with_output() {
            Ok(out) => {
                let mut lines = Vec::new();
                for l in String::from_utf8_lossy(&out.stdout).lines() {
                    lines.push(l.to_string());
                }
                for l in String::from_utf8_lossy(&out.stderr).lines() {
                    lines.push(format!("[ERR] {}", l));
                }
                if lines.is_empty() {
                    lines.push(if out.status.success() {
                        "(Program exited with 0, no output)".to_string()
                    } else {
                        format!("(Exited with {})", out.status)
                    });
                }
                self.output = lines;
                self.status_msg = if out.status.success() {
                    "Run OK".to_string()
                } else {
                    "Run failed".to_string()
                };
            }
            Err(e) => {
                self.output = vec![format!("Run error: {}", e)];
            }
        }
    }

    pub fn insert_char(&mut self, ch: char) {
        let mut chars: Vec<char> = self.lines[self.cursor_row].chars().collect();
        let idx = self.cursor_col.min(chars.len());
        chars.insert(idx, ch);
        self.lines[self.cursor_row] = chars.into_iter().collect();
        self.cursor_col = idx + 1;
        self.dirty = true;
    }

    pub fn insert_newline(&mut self) {
        let line = self.lines[self.cursor_row].clone();
        let chars: Vec<char> = line.chars().collect();
        let idx = self.cursor_col.min(chars.len());
        let left: String = chars[..idx].iter().collect();
        let right: String = chars[idx..].iter().collect();

        // Preserve indentation + extra 4 spaces after '{'
        let mut indent: usize = left.chars().take_while(|c| *c == ' ').count();
        if left.trim_end().ends_with('{') {
            indent += 4;
        }
        let pad = " ".repeat(indent);
        self.lines[self.cursor_row] = left;
        self.lines.insert(self.cursor_row + 1, format!("{}{}", pad, right));
        self.cursor_row += 1;
        self.cursor_col = indent;
        self.dirty = true;
    }

    pub fn backspace(&mut self) {
        if self.cursor_col > 0 {
            let mut chars: Vec<char> = self.lines[self.cursor_row].chars().collect();
            let idx = self.cursor_col.min(chars.len());
            if idx > 0 {
                chars.remove(idx - 1);
                self.lines[self.cursor_row] = chars.into_iter().collect();
                self.cursor_col = idx - 1;
                self.dirty = true;
            }
        } else if self.cursor_row > 0 {
            let cur = self.lines.remove(self.cursor_row);
            self.cursor_row -= 1;
            let prev_len = self.lines[self.cursor_row].chars().count();
            self.lines[self.cursor_row].push_str(&cur);
            self.cursor_col = prev_len;
            self.dirty = true;
        }
    }

    pub fn delete(&mut self) {
        let mut chars: Vec<char> = self.lines[self.cursor_row].chars().collect();
        if self.cursor_col < chars.len() {
            chars.remove(self.cursor_col);
            self.lines[self.cursor_row] = chars.into_iter().collect();
            self.dirty = true;
        } else if self.cursor_row + 1 < self.lines.len() {
            let next = self.lines.remove(self.cursor_row + 1);
            self.lines[self.cursor_row].push_str(&next);
            self.dirty = true;
        }
    }

    pub fn move_up(&mut self) {
        if self.cursor_row > 0 {
            self.cursor_row -= 1;
            self.clamp_col();
        }
    }

    pub fn move_down(&mut self) {
        if self.cursor_row + 1 < self.lines.len() {
            self.cursor_row += 1;
            self.clamp_col();
        }
    }

    pub fn move_left(&mut self) {
        if self.cursor_col > 0 {
            self.cursor_col -= 1;
        } else if self.cursor_row > 0 {
            self.cursor_row -= 1;
            self.cursor_col = self.lines[self.cursor_row].chars().count();
        }
    }

    pub fn move_right(&mut self) {
        let len = self.lines[self.cursor_row].chars().count();
        if self.cursor_col < len {
            self.cursor_col += 1;
        } else if self.cursor_row + 1 < self.lines.len() {
            self.cursor_row += 1;
            self.cursor_col = 0;
        }
    }

    fn clamp_col(&mut self) {
        let len = self.lines[self.cursor_row].chars().count();
        if self.cursor_col > len {
            self.cursor_col = len;
        }
    }
}

fn collect_vyom_files(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(entries) = fs::read_dir(dir) {
        for e in entries.flatten() {
            let p = e.path();
            let name = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
            if name.starts_with('.') || name == "target" {
                continue;
            }
            if p.is_dir() {
                out.extend(collect_vyom_files(&p));
            } else if p.extension().and_then(|s| s.to_str()) == Some("vyom") {
                out.push(p);
            }
        }
    }
    out
}

fn extract_line(msg: &str) -> usize {
    if let Some(pos) = msg.find("line ") {
        let digits: String = msg[pos + 5..].chars().take_while(|c| c.is_ascii_digit()).collect();
        if let Ok(n) = digits.parse::<usize>() {
            return n.saturating_sub(1);
        }
    }
    0
}

fn highlight_vyom_line(line: &str, max_width: usize) -> String {
    let chars: Vec<char> = line.chars().collect();
    let limit = chars.len().min(max_width);
    let mut out = String::new();
    let mut i = 0usize;

    while i < limit {
        let ch = chars[i];
        if ch == '/' && i + 1 < limit && chars[i + 1] == '/' {
            let rest: String = chars[i..limit].iter().collect();
            out.push_str(&format!("\x1b[90m{}\x1b[0m", rest));
            break;
        }
        if ch == '"' || ch == '\'' {
            let quote = ch;
            let start = i;
            i += 1;
            while i < limit {
                if chars[i] == '\\' && i + 1 < limit {
                    i += 2;
                    continue;
                }
                if chars[i] == quote {
                    i += 1;
                    break;
                }
                i += 1;
            }
            let s: String = chars[start..i].iter().collect();
            out.push_str(&format!("\x1b[33m{}\x1b[0m", s));
            continue;
        }
        if ch.is_ascii_digit() {
            let start = i;
            while i < limit && (chars[i].is_ascii_digit() || chars[i] == '.') {
                i += 1;
            }
            let s: String = chars[start..i].iter().collect();
            out.push_str(&format!("\x1b[32m{}\x1b[0m", s));
            continue;
        }
        if ch.is_ascii_alphabetic() || ch == '_' {
            let start = i;
            while i < limit && (chars[i].is_ascii_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            let word: String = chars[start..i].iter().collect();
            if KW_FLOW.contains(&word.as_str()) {
                out.push_str(&format!("\x1b[1;34m{}\x1b[0m", word));
            } else if KW_DECL.contains(&word.as_str()) {
                out.push_str(&format!("\x1b[1;35m{}\x1b[0m", word));
            } else if KW_TYPES.contains(&word.as_str()) {
                out.push_str(&format!("\x1b[36m{}\x1b[0m", word));
            } else if word == "show" {
                out.push_str(&format!("\x1b[33m{}\x1b[0m", word));
            } else {
                out.push_str(&word);
            }
            continue;
        }
        out.push(ch);
        i += 1;
    }
    out
}

fn term_size() -> (usize, usize) {
    #[cfg(unix)]
    {
        if let Ok(out) = Command::new("stty")
            .arg("size")
            .stdin(std::process::Stdio::inherit())
            .output()
        {
            let txt = String::from_utf8_lossy(&out.stdout);
            let mut parts = txt.split_whitespace();
            if let (Some(r), Some(c)) = (parts.next(), parts.next()) {
                if let (Ok(rows), Ok(cols)) = (r.parse::<usize>(), c.parse::<usize>()) {
                    return (rows.max(12), cols.max(40));
                }
            }
        }
    }
    (24, 80)
}

pub fn run_ide(initial_file: Option<&str>) {
    if !io::stdin().is_terminal() {
        eprintln!("vyom ide requires an interactive terminal.");
        return;
    }

    #[cfg(unix)]
    {
        struct IdeTermGuard {
            saved: String,
        }
        impl Drop for IdeTermGuard {
            fn drop(&mut self) {
                let mut out = io::stdout();
                let _ = write!(out, "\x1b[?1049l\x1b[?25h");
                let _ = out.flush();
                let _ = Command::new("stty")
                    .arg(&self.saved)
                    .stdin(std::process::Stdio::inherit())
                    .status();
            }
        }

        let saved_out = match Command::new("stty")
            .arg("-g")
            .stdin(std::process::Stdio::inherit())
            .output()
        {
            Ok(o) => o,
            Err(e) => {
                eprintln!("Failed to initialize terminal: {}", e);
                return;
            }
        };
        let saved = String::from_utf8_lossy(&saved_out.stdout).trim().to_string();
        let _guard = IdeTermGuard { saved };

        let _ = Command::new("stty")
            .args(["raw", "-echo"])
            .stdin(std::process::Stdio::inherit())
            .status();

        let mut stdout = io::stdout();
        let _ = write!(stdout, "\x1b[?1049h");
        let _ = stdout.flush();

        let mut state = IdeState::new(initial_file);
        let mut stdin = io::stdin().lock();
        let mut byte = [0u8; 1];

        loop {
            let (rows, cols) = term_size();
            let out_rows = 6usize;
            let body_rows = rows.saturating_sub(out_rows + 3).max(4);
            if state.cursor_row < state.scroll_row {
                state.scroll_row = state.cursor_row;
            } else if state.cursor_row >= state.scroll_row + body_rows {
                state.scroll_row = state.cursor_row + 1 - body_rows;
            }

            let sidebar_w = if state.show_files { 24usize } else { 0usize };
            let gutter_w = 5usize;
            let code_w = cols.saturating_sub(sidebar_w + gutter_w + 1).max(10);

            // Render screen
            let mut frame = String::with_capacity(4096);
            frame.push_str("\x1b[?25l\x1b[H");

            // 1. Title Bar
            let dirty_mark = if state.dirty { "*" } else { "" };
            let title = format!(
                " VYOM IDE | {}{} | Ln {}, Col {} | ^R Run  ^F Fmt  ^S Save  ^O Files  ^Q Quit",
                state.file_path.display(),
                dirty_mark,
                state.cursor_row + 1,
                state.cursor_col + 1
            );
            frame.push_str(&format!("\x1b[7m{:<width$}\x1b[0m\r\n", title.chars().take(cols).collect::<String>(), width = cols));

            // 2. Editor + Optional File Sidebar
            for r in 0..body_rows {
                if state.show_files {
                    let f_str = if r < state.files.len() {
                        let name = state.files[r].to_string_lossy();
                        let truncated: String = name.chars().take(sidebar_w - 2).collect();
                        if r == state.file_idx {
                            format!("\x1b[7m {:<w$}\x1b[0m", truncated, w = sidebar_w - 2)
                        } else {
                            format!(" {:<w$}", truncated, w = sidebar_w - 2)
                        }
                    } else {
                        " ".repeat(sidebar_w - 1)
                    };
                    frame.push_str(&f_str);
                    frame.push('\u{2502}');
                }

                let line_idx = state.scroll_row + r;
                if line_idx < state.lines.len() {
                    let is_err = state.diagnostic.as_ref().map(|(el, _)| *el == line_idx).unwrap_or(false);
                    if is_err {
                        frame.push_str(&format!("\x1b[31m{:>4} \x1b[0m", line_idx + 1));
                    } else {
                        frame.push_str(&format!("\x1b[90m{:>4} \x1b[0m", line_idx + 1));
                    }
                    frame.push_str(&highlight_vyom_line(&state.lines[line_idx], code_w));
                } else {
                    frame.push_str("\x1b[90m   ~ \x1b[0m");
                }
                frame.push_str("\x1b[K\r\n");
            }

            // 3. Status / Diagnostics Bar
            let diag_text = match &state.diagnostic {
                Some((_, msg)) => format!("ERR: {}", msg),
                None => format!("OK | {}", state.status_msg),
            };
            let diag_color = if state.diagnostic.is_some() { "\x1b[41;37m" } else { "\x1b[44;37m" };
            frame.push_str(&format!(
                "{}{:<width$}\x1b[0m\r\n",
                diag_color,
                diag_text.chars().take(cols).collect::<String>(),
                width = cols
            ));

            // 4. Output Pane
            frame.push_str(&format!("\x1b[90m{}\x1b[0m\x1b[K\r\n", "─".repeat(cols.min(80))));
            for r in 0..out_rows {
                let line = state.output.get(r).map(|s| s.as_str()).unwrap_or("");
                let clipped: String = line.chars().take(cols).collect();
                frame.push_str(&format!("{}\x1b[K", clipped));
                if r + 1 < out_rows {
                    frame.push_str("\r\n");
                }
            }

            // Position cursor in code pane
            let screen_row = (state.cursor_row - state.scroll_row) + 2;
            let screen_col = sidebar_w + gutter_w + state.cursor_col + 1;
            frame.push_str(&format!("\x1b[{};{}H\x1b[?25h", screen_row, screen_col));
            let _ = stdout.write_all(frame.as_bytes());
            let _ = stdout.flush();

            // Read next key
            if stdin.read(&mut byte).unwrap_or(0) == 0 {
                break;
            }
            match byte[0] {
                0x11 => break, // Ctrl-Q
                0x12 => state.run_current(), // Ctrl-R
                0x06 => state.format(),      // Ctrl-F
                0x13 => state.save(),        // Ctrl-S
                0x0f => {
                    // Ctrl-O: cycle to next .vyom file in workspace, or toggle sidebar
                    if !state.show_files {
                        state.show_files = true;
                    } else if !state.files.is_empty() {
                        state.file_idx = (state.file_idx + 1) % state.files.len();
                        let p = state.files[state.file_idx].clone();
                        state.load_file(&p);
                    }
                }
                b'\r' | b'\n' => {
                    state.insert_newline();
                    state.refresh_diagnostics();
                }
                b'\t' => {
                    for _ in 0..4 {
                        state.insert_char(' ');
                    }
                }
                0x7f | 0x08 => {
                    state.backspace();
                    state.refresh_diagnostics();
                }
                0x1b => {
                    let mut seq = [0u8; 2];
                    if stdin.read(&mut seq[0..1]).unwrap_or(0) == 0 {
                        continue;
                    }
                    if seq[0] == b'[' {
                        if stdin.read(&mut seq[1..2]).unwrap_or(0) == 0 {
                            continue;
                        }
                        match seq[1] {
                            b'A' => state.move_up(),
                            b'B' => state.move_down(),
                            b'C' => state.move_right(),
                            b'D' => state.move_left(),
                            b'H' => state.cursor_col = 0,
                            b'F' => state.cursor_col = state.lines[state.cursor_row].chars().count(),
                            b'3' => {
                                let mut tilde = [0u8; 1];
                                if stdin.read(&mut tilde).unwrap_or(0) > 0 && tilde[0] == b'~' {
                                    state.delete();
                                    state.refresh_diagnostics();
                                }
                            }
                            _ => {}
                        }
                    }
                }
                b if b >= 0x20 => {
                    if b < 0x80 {
                        state.insert_char(b as char);
                        state.refresh_diagnostics();
                    } else {
                        let extra = if (b & 0xE0) == 0xC0 {
                            1
                        } else if (b & 0xF0) == 0xE0 {
                            2
                        } else if (b & 0xF8) == 0xF0 {
                            3
                        } else {
                            0
                        };
                        if extra > 0 {
                            let mut utf8 = vec![b];
                            let mut rest = vec![0u8; extra];
                            if stdin.read_exact(&mut rest).is_ok() {
                                utf8.extend_from_slice(&rest);
                                if let Ok(s) = std::str::from_utf8(&utf8) {
                                    for ch in s.chars() {
                                        state.insert_char(ch);
                                    }
                                    state.refresh_diagnostics();
                                }
                            }
                        }
                    }
                }
                _ => {}
            }
        }
    }
}
