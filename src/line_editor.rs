use std::fs;
use std::io::{self, BufRead, IsTerminal, Read, Write};
use std::path::PathBuf;
use std::process::Command;

pub struct LineEditor {
    history: Vec<String>,
    history_path: Option<PathBuf>,
}

impl LineEditor {
    pub fn new() -> Self {
        let history_path = std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".vyom_history"));
        let mut history = Vec::new();
        if let Some(p) = &history_path {
            if let Ok(content) = fs::read_to_string(p) {
                for line in content.lines() {
                    if !line.is_empty() {
                        history.push(line.to_string());
                    }
                }
            }
        }
        Self {
            history,
            history_path,
        }
    }

    pub fn add_history(&mut self, line: &str) {
        let trimmed = line.trim_end_matches(&['\r', '\n'][..]);
        if trimmed.is_empty() {
            return;
        }
        if self.history.last().map(|s| s.as_str()) != Some(trimmed) {
            self.history.push(trimmed.to_string());
            if self.history.len() > 1000 {
                let excess = self.history.len() - 1000;
                self.history.drain(0..excess);
            }
        }
    }

    pub fn save_history(&self) {
        if let Some(p) = &self.history_path {
            let _ = fs::write(p, self.history.join("\n") + "\n");
        }
    }

    /// Read a line with cursor movement & history when stdin is a TTY; falls back to `read_line` when piped.
    pub fn read_line(&mut self, prompt: &str) -> io::Result<Option<String>> {
        let stdin = io::stdin();
        if !stdin.is_terminal() {
            print!("{}", prompt);
            io::stdout().flush()?;
            let mut line = String::new();
            let n = stdin.lock().read_line(&mut line)?;
            if n == 0 {
                return Ok(None);
            }
            return Ok(Some(line));
        }

        #[cfg(unix)]
        {
            self.read_line_unix_tty(prompt)
        }
        #[cfg(not(unix))]
        {
            print!("{}", prompt);
            io::stdout().flush()?;
            let mut line = String::new();
            let n = stdin.lock().read_line(&mut line)?;
            if n == 0 {
                return Ok(None);
            }
            Ok(Some(line))
        }
    }

    #[cfg(unix)]
    fn read_line_unix_tty(&mut self, prompt: &str) -> io::Result<Option<String>> {
        struct RawGuard {
            saved: String,
        }
        impl Drop for RawGuard {
            fn drop(&mut self) {
                let _ = Command::new("stty")
                    .arg(&self.saved)
                    .stdin(std::process::Stdio::inherit())
                    .status();
            }
        }

        let saved_out = Command::new("stty")
            .arg("-g")
            .stdin(std::process::Stdio::inherit())
            .output()?;
        if !saved_out.status.success() {
            print!("{}", prompt);
            io::stdout().flush()?;
            let mut line = String::new();
            let n = io::stdin().lock().read_line(&mut line)?;
            return Ok(if n == 0 { None } else { Some(line) });
        }
        let saved = String::from_utf8_lossy(&saved_out.stdout).trim().to_string();
        let _guard = RawGuard { saved };

        let _ = Command::new("stty")
            .args(["raw", "-echo"])
            .stdin(std::process::Stdio::inherit())
            .status()?;

        let mut stdout = io::stdout();
        let mut stdin = io::stdin().lock();
        let mut chars: Vec<char> = Vec::new();
        let mut cursor: usize = 0;
        let mut hist_idx: Option<usize> = None;
        let mut draft: Vec<char> = Vec::new();

        let redraw = |out: &mut io::Stdout, buf: &[char], cur: usize| -> io::Result<()> {
            let s: String = buf.iter().collect();
            write!(out, "\r\x1b[K{}{}", prompt, s)?;
            let back = buf.len().saturating_sub(cur);
            if back > 0 {
                write!(out, "\x1b[{}D", back)?;
            }
            out.flush()
        };

        redraw(&mut stdout, &chars, cursor)?;

        let mut byte = [0u8; 1];
        loop {
            if stdin.read(&mut byte)? == 0 {
                write!(stdout, "\r\n")?;
                stdout.flush()?;
                return Ok(None);
            }
            match byte[0] {
                b'\r' | b'\n' => {
                    write!(stdout, "\r\n")?;
                    stdout.flush()?;
                    let mut out: String = chars.into_iter().collect();
                    out.push('\n');
                    return Ok(Some(out));
                }
                0x03 => {
                    // Ctrl-C
                    write!(stdout, "^C\r\n")?;
                    stdout.flush()?;
                    return Ok(Some(String::new()));
                }
                0x04 => {
                    // Ctrl-D
                    if chars.is_empty() {
                        write!(stdout, "\r\n")?;
                        stdout.flush()?;
                        return Ok(None);
                    } else if cursor < chars.len() {
                        chars.remove(cursor);
                        redraw(&mut stdout, &chars, cursor)?;
                    }
                }
                0x7f | 0x08 => {
                    // Backspace
                    if cursor > 0 {
                        cursor -= 1;
                        chars.remove(cursor);
                        redraw(&mut stdout, &chars, cursor)?;
                    }
                }
                0x01 => {
                    // Ctrl-A (Home)
                    cursor = 0;
                    redraw(&mut stdout, &chars, cursor)?;
                }
                0x05 => {
                    // Ctrl-E (End)
                    cursor = chars.len();
                    redraw(&mut stdout, &chars, cursor)?;
                }
                0x1b => {
                    // Escape sequence
                    let mut seq = [0u8; 2];
                    if stdin.read(&mut seq[0..1])? == 0 {
                        continue;
                    }
                    if seq[0] == b'[' {
                        if stdin.read(&mut seq[1..2])? == 0 {
                            continue;
                        }
                        match seq[1] {
                            b'D' => {
                                if cursor > 0 {
                                    cursor -= 1;
                                    redraw(&mut stdout, &chars, cursor)?;
                                }
                            }
                            b'C' => {
                                if cursor < chars.len() {
                                    cursor += 1;
                                    redraw(&mut stdout, &chars, cursor)?;
                                }
                            }
                            b'H' => {
                                cursor = 0;
                                redraw(&mut stdout, &chars, cursor)?;
                            }
                            b'F' => {
                                cursor = chars.len();
                                redraw(&mut stdout, &chars, cursor)?;
                            }
                            b'A' => {
                                // Up arrow -> older history
                                if !self.history.is_empty() {
                                    let next_idx = match hist_idx {
                                        None => {
                                            draft = chars.clone();
                                            self.history.len() - 1
                                        }
                                        Some(0) => 0,
                                        Some(i) => i - 1,
                                    };
                                    hist_idx = Some(next_idx);
                                    chars = self.history[next_idx].chars().collect();
                                    cursor = chars.len();
                                    redraw(&mut stdout, &chars, cursor)?;
                                }
                            }
                            b'B' => {
                                // Down arrow -> newer history
                                if let Some(i) = hist_idx {
                                    if i + 1 < self.history.len() {
                                        let next_idx = i + 1;
                                        hist_idx = Some(next_idx);
                                        chars = self.history[next_idx].chars().collect();
                                    } else {
                                        hist_idx = None;
                                        chars = draft.clone();
                                    }
                                    cursor = chars.len();
                                    redraw(&mut stdout, &chars, cursor)?;
                                }
                            }
                            b'3' => {
                                // Delete key: ESC [ 3 ~
                                let mut tilde = [0u8; 1];
                                if stdin.read(&mut tilde)? > 0 && tilde[0] == b'~' && cursor < chars.len() {
                                    chars.remove(cursor);
                                    redraw(&mut stdout, &chars, cursor)?;
                                }
                            }
                            _ => {}
                        }
                    }
                }
                b if b >= 0x20 => {
                    // Printable ASCII or UTF-8 lead byte
                    let ch = if b < 0x80 {
                        b as char
                    } else {
                        let width = if (b & 0xE0) == 0xC0 {
                            2
                        } else if (b & 0xF0) == 0xE0 {
                            3
                        } else {
                            4
                        };
                        let mut utf = vec![b];
                        for _ in 1..width {
                            let mut next = [0u8; 1];
                            if stdin.read(&mut next)? == 0 {
                                break;
                            }
                            utf.push(next[0]);
                        }
                        match std::str::from_utf8(&utf) {
                            Ok(s) => s.chars().next().unwrap_or('?'),
                            Err(_) => continue,
                        }
                    };
                    chars.insert(cursor, ch);
                    cursor += 1;
                    redraw(&mut stdout, &chars, cursor)?;
                }
                _ => {}
            }
        }
    }
}
