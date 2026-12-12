use std::collections::{HashMap, HashSet};
use std::io::{self, BufRead, Read, Write};

use crate::ast::Stmt;
use crate::lexer::{Lexer, TokenType};
use crate::parser::Parser;
use crate::type_checker::TypeChecker;

const KEYWORDS: &[&str] = &[
    "const", "var", "when", "else", "while", "for", "loop", "to", "step",
    "true", "false", "null", "fn", "function", "give", "show", "break",
    "try", "catch", "throw", "set", "array", "match", "case", "guard", "is",
    "class", "extends", "implements", "interface", "abstract",
    "static", "public", "private", "protected", "new", "this", "super", "import",
];

const TYPE_KEYWORDS: &[&str] = &[
    "int", "float", "number", "str", "string", "bool", "boolean",
    "list", "tuple", "dict", "set", "array", "any", "object",
];

const BUILTINS: &[&str] = &[
    "show", "toString", "len", "range", "typeOf", "assert", "exit",
    "readFile", "writeFile", "regexMatch", "regexSearch", "regexFindAll",
    "regexMatchDict", "globMatch", "matchPattern", "Promise",
    "abs", "min", "max", "pow", "sqrt", "floor", "ceil",
    "split", "join", "trim", "push", "pop", "keys", "values",
    "jsonParse", "jsonStringify", "time", "sleep", "input", "env", "toInt", "toFloat",
];

pub fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn keyword_doc(kw: &str) -> Option<&'static str> {
    match kw {
        "fn" => Some("Define a function: `fn name(params) { ... }`"),
        "function" => Some("Define a function: `function name(params) { ... }`"),
        "give" => Some("Return a value from a function: `give expr;`"),
        "when" => Some("Conditional branch: `when (cond) { ... } else { ... }`"),
        "else" => Some("Alternative branch for `when`"),
        "while" => Some("While loop: `while (cond) { ... }`"),
        "for" => Some("Range loop: `for i = start to end [step s] { ... }`"),
        "loop" => Some("Infinite loop (exit with `break`): `loop { ... }`"),
        "break" => Some("Exit the innermost loop"),
        "match" => Some("Pattern matching: `match expr { case pattern: ... }`"),
        "case" => Some("Pattern arm inside `match`"),
        "guard" => Some("Guard condition on a `case` arm"),
        "is" => Some("Pattern test expression: `expr is pattern`"),
        "class" => Some("Define a class: `class Name [extends Parent] [implements Iface] { ... }`"),
        "extends" => Some("Inherit from a superclass: `class Child extends Parent { ... }`"),
        "implements" => Some("Implement one or more interfaces: `class C implements I1, I2 { ... }`"),
        "interface" => Some("Define an interface contract: `interface Name { fn method(); }`"),
        "abstract" => Some("Declare an abstract class or abstract method"),
        "static" => Some("Declare a static class field or method"),
        "public" => Some("Public member visibility (default)"),
        "private" => Some("Private member visibility (accessible only inside declaring class)"),
        "protected" => Some("Protected member visibility (accessible in class and subclasses)"),
        "new" => Some("Instantiate a class: `new ClassName(args)`"),
        "this" => Some("Reference to the current class instance inside a method"),
        "super" => Some("Call a superclass method: `super.method(args)`"),
        "const" => Some("Declare a constant: `const name = value;`"),
        "var" => Some("Declare a mutable variable: `var name = value;`"),
        "set" => Some("Declare a variable or set literal"),
        "show" => Some("Print value(s) to stdout"),
        "try" => Some("Begin exception-handling block: `try { ... } catch (err) { ... }`"),
        "catch" => Some("Catch block for `try`"),
        "throw" => Some("Throw an error value: `throw expr;`"),
        "true" => Some("Boolean true literal"),
        "false" => Some("Boolean false literal"),
        "null" => Some("Null literal (`None`)"),
        _ => None,
    }
}

fn builtin_doc(name: &str) -> Option<&'static str> {
    match name {
        "show" => Some("`show(*args)` — Print values to standard output."),
        "toString" => Some("`toString(value)` — Convert any value to its string representation."),
        "len" => Some("`len(collection)` — Return the length of a string, list, tuple, dict, or set."),
        "typeOf" => Some("`typeOf(value)` — Return the Vyom type name of a value."),
        "assert" => Some("`assert(cond[, msg])` — Raise an error if `cond` is falsy."),
        "readFile" => Some("`readFile(path)` — Read UTF-8 text from a file."),
        "writeFile" => Some("`writeFile(path, content)` — Write text to a file."),
        "regexMatch" => Some("`regexMatch(pattern, text)` — Match regex at start of text."),
        "regexSearch" => Some("`regexSearch(pattern, text)` — Search for regex anywhere in text."),
        "regexFindAll" => Some("`regexFindAll(pattern, text)` — Find all regex matches."),
        "regexMatchDict" => Some("`regexMatchDict(pattern, text)` — Return match dict or null."),
        "globMatch" => Some("`globMatch(pattern, path)` — Match a path against a glob pattern."),
        "matchPattern" => Some("`matchPattern(value, pattern)` — Structural pattern match helper."),
        _ => None,
    }
}

pub struct LspServer {
    pub documents: HashMap<String, String>,
    pub running: bool,
}

impl LspServer {
    pub fn new() -> Self {
        Self {
            documents: HashMap::new(),
            running: true,
        }
    }

    pub fn analyze_content(&self, content: &str) -> Vec<(usize, usize, String)> {
        self.analyze_content_with_uri(content, None)
    }

    pub fn analyze_content_with_uri(&self, content: &str, uri: Option<&str>) -> Vec<(usize, usize, String)> {
        let mut diags = Vec::new();
        let tokens = match Lexer::new(content).lex() {
            Ok(t) => t,
            Err(e) => {
                diags.push((0, 0, e));
                return diags;
            }
        };
        let ast = match Parser::new(tokens).parse() {
            Ok(a) => a,
            Err(e) => {
                let (line, col) = extract_line_col(&e);
                diags.push((line, col, e));
                return diags;
            }
        };
        let mut tc = TypeChecker::new();
        if let Some(u) = uri {
            if let Some(path_str) = u.strip_prefix("file://") {
                if let Some(parent) = std::path::Path::new(path_str).parent() {
                    tc.base_dir = parent.to_path_buf();
                }
            }
        }
        if let Err(e) = tc.check(&ast) {
            diags.push((0, 0, e));
        }
        diags
    }

    fn extract_symbols(&self, content: &str) -> (HashMap<String, String>, HashMap<String, String>) {
        let mut funcs = HashMap::new();
        let mut vars = HashMap::new();
        if let Ok(tokens) = Lexer::new(content).lex() {
            if let Ok(stmts) = Parser::new(tokens).parse() {
                for s in &stmts {
                    match s {
                        Stmt::FunctionStmt { name, params, param_types, return_type, .. } => {
                            let pstr: Vec<String> = params
                                .iter()
                                .map(|p| {
                                    if let Some(t) = param_types.get(p) {
                                        format!("{}: {}", p, t)
                                    } else {
                                        p.clone()
                                    }
                                })
                                .collect();
                            let rstr = return_type.as_ref().map(|r| format!(": {}", r)).unwrap_or_default();
                            funcs.insert(name.clone(), format!("fn {}({}){}", name, pstr.join(", "), rstr));
                        }
                        Stmt::LetStmt { name, is_const, type_ann, .. } => {
                            let kind = if *is_const { "const" } else { "var" };
                            let tstr = type_ann.as_ref().map(|t| format!(": {}", t)).unwrap_or_default();
                            vars.insert(name.clone(), format!("{} {}{}", kind, name, tstr));
                        }
                        _ => {}
                    }
                }
            }
        }
        (funcs, vars)
    }

    fn extract_symbol_locations(&self, content: &str) -> Vec<(String, usize, usize, usize, usize)> {
        // Returns (name, lsp_symbol_kind, line0, col0, len)
        let mut out = Vec::new();
        if let Ok(tokens) = Lexer::new(content).lex() {
            let mut i = 0usize;
            while i + 1 < tokens.len() {
                let kind = match tokens[i].ty {
                    TokenType::Function => Some(12usize),  // Function
                    TokenType::Class => Some(5usize),      // Class
                    TokenType::Interface => Some(11usize), // Interface
                    TokenType::Var | TokenType::Const | TokenType::Set => Some(13usize), // Variable
                    _ => None,
                };
                if let Some(k) = kind {
                    if tokens[i + 1].ty == TokenType::Ident {
                        let t = &tokens[i + 1];
                        out.push((
                            t.lexeme.clone(),
                            k,
                            t.lineno.saturating_sub(1),
                            t.col.saturating_sub(1),
                            t.lexeme.chars().count(),
                        ));
                    }
                }
                i += 1;
            }
        }
        out
    }

    pub fn semantic_tokens(&self, content: &str) -> Vec<usize> {
        let mut raw: Vec<(usize, usize, usize, usize)> = Vec::new();
        if let Ok(tokens) = Lexer::new(content).lex() {
            for tok in tokens {
                if tok.ty == TokenType::Eof || tok.lexeme.is_empty() {
                    continue;
                }
                let line0 = tok.lineno.saturating_sub(1);
                let col0 = tok.col.saturating_sub(1);
                let len = tok.lexeme.chars().count();
                let ttype = if KEYWORDS.contains(&tok.lexeme.as_str())
                    || matches!(tok.ty, TokenType::True | TokenType::False | TokenType::Null)
                {
                    0
                } else if tok.ty == TokenType::String {
                    3
                } else if tok.ty == TokenType::Number {
                    4
                } else if matches!(
                    tok.ty,
                    TokenType::Plus
                        | TokenType::Minus
                        | TokenType::Star
                        | TokenType::Slash
                        | TokenType::Perc
                        | TokenType::Bang
                        | TokenType::Eq
                        | TokenType::Lt
                        | TokenType::Gt
                        | TokenType::EqEq
                        | TokenType::BangEq
                        | TokenType::Lte
                        | TokenType::Gte
                        | TokenType::AndAnd
                        | TokenType::OrOr
                        | TokenType::Pipe
                ) {
                    6
                } else if tok.ty == TokenType::Ident {
                    if TYPE_KEYWORDS.contains(&tok.lexeme.as_str()) {
                        7
                    } else if BUILTINS.contains(&tok.lexeme.as_str()) {
                        1
                    } else {
                        2
                    }
                } else {
                    continue;
                };
                raw.push((line0, col0, len, ttype));
            }
        }
        raw.sort_by_key(|t| (t.0, t.1));
        let mut data = Vec::with_capacity(raw.len() * 5);
        let (mut prev_line, mut prev_col) = (0usize, 0usize);
        for (l, c, len, tt) in raw {
            let dl = l - prev_line;
            let ds = if dl > 0 { c } else { c.saturating_sub(prev_col) };
            data.extend_from_slice(&[dl, ds, len, tt, 0]);
            prev_line = l;
            prev_col = c;
        }
        data
    }

    pub fn completions_json(&self, content: &str) -> String {
        let mut items = Vec::new();
        let mut seen = HashSet::new();
        for kw in KEYWORDS {
            seen.insert((*kw).to_string());
            let doc = keyword_doc(kw).unwrap_or("");
            items.push(format!(
                "{{\"label\":{},\"kind\":14,\"detail\":\"keyword\",\"documentation\":{}}}",
                json_escape(kw),
                json_escape(doc)
            ));
        }
        for t in TYPE_KEYWORDS {
            if seen.insert((*t).to_string()) {
                items.push(format!("{{\"label\":{},\"kind\":25,\"detail\":\"type\"}}", json_escape(t)));
            }
        }
        for b in BUILTINS {
            if seen.insert((*b).to_string()) {
                let doc = builtin_doc(b).unwrap_or("");
                items.push(format!(
                    "{{\"label\":{},\"kind\":3,\"detail\":\"builtin\",\"documentation\":{}}}",
                    json_escape(b),
                    json_escape(doc)
                ));
            }
        }
        let (funcs, vars) = self.extract_symbols(content);
        for (name, sig) in funcs {
            if seen.insert(name.clone()) {
                items.push(format!(
                    "{{\"label\":{},\"kind\":3,\"detail\":{}}}",
                    json_escape(&name),
                    json_escape(&sig)
                ));
            }
        }
        for (name, sig) in vars {
            if seen.insert(name.clone()) {
                items.push(format!(
                    "{{\"label\":{},\"kind\":6,\"detail\":{}}}",
                    json_escape(&name),
                    json_escape(&sig)
                ));
            }
        }
        format!("[{}]", items.join(","))
    }

    pub fn hover_json(&self, content: &str, line: usize, ch: usize) -> String {
        let word = word_at(content, line, ch);
        if word.is_empty() {
            return "null".to_string();
        }
        let doc = if let Some(d) = keyword_doc(&word) {
            Some(format!("**keyword** `{}`\n\n{}", word, d))
        } else if let Some(d) = builtin_doc(&word) {
            Some(format!("**builtin**\n\n{}", d))
        } else if TYPE_KEYWORDS.contains(&word.as_str()) {
            Some(format!("**type** `{}`", word))
        } else {
            let (funcs, vars) = self.extract_symbols(content);
            if let Some(sig) = funcs.get(&word) {
                Some(format!("```vyom\n{}\n```", sig))
            } else {
                vars.get(&word).map(|sig| format!("```vyom\n{}\n```", sig))
            }
        };
        match doc {
            Some(d) => format!("{{\"contents\":{{\"kind\":\"markdown\",\"value\":{}}}}}", json_escape(&d)),
            None => "null".to_string(),
        }
    }

    pub fn handle_message(&mut self, msg: &str) -> Option<String> {
        let root = parse_json(msg).ok()?;
        let method = root.get_str("method").unwrap_or_default();
        let id_raw = root.get_id_json();
        let params = root.get("params");

        let get_uri = || -> Option<String> {
            params
                .and_then(|p| p.get("textDocument"))
                .and_then(|td| td.get_str("uri"))
        };

        match method.as_str() {
            "initialize" => {
                let id = id_raw.unwrap_or_else(|| "1".to_string());
                Some(format!(
                    "{{\"jsonrpc\":\"2.0\",\"id\":{},\"result\":{{\"capabilities\":{{\"textDocumentSync\":{{\"openClose\":true,\"change\":1,\"save\":true}},\"completionProvider\":{{\"resolveProvider\":false,\"triggerCharacters\":[\".\",\":\",\" \",\"\\n\"]}},\"hoverProvider\":true,\"definitionProvider\":true,\"documentSymbolProvider\":true,\"documentFormattingProvider\":true,\"semanticTokensProvider\":{{\"legend\":{{\"tokenTypes\":[\"keyword\",\"function\",\"variable\",\"string\",\"number\",\"comment\",\"operator\",\"type\",\"class\",\"interface\"],\"tokenModifiers\":[\"declaration\",\"definition\",\"readonly\",\"static\"]}},\"full\":true}}}}}}}}",
                    id
                ))
            }
            "textDocument/didOpen" => {
                let td = params.and_then(|p| p.get("textDocument"));
                if let (Some(uri), Some(text)) = (td.and_then(|t| t.get_str("uri")), td.and_then(|t| t.get_str("text"))) {
                    let diags = self.analyze_content_with_uri(&text, Some(&uri));
                    self.documents.insert(uri.clone(), text);
                    return Some(diagnostics_notification(&uri, &diags));
                }
                None
            }
            "textDocument/didChange" | "textDocument/didSave" => {
                if let Some(uri) = get_uri() {
                    if let Some(changes) = params.and_then(|p| p.get("contentChanges")).and_then(|c| c.as_arr()) {
                        for ch in changes {
                            if let Some(t) = ch.get_str("text") {
                                self.documents.insert(uri.clone(), t);
                            }
                        }
                    } else if let Some(text) = params.and_then(|p| p.get_str("text")) {
                        self.documents.insert(uri.clone(), text);
                    }
                    let text = self.documents.get(&uri).cloned().unwrap_or_default();
                    let diags = self.analyze_content_with_uri(&text, Some(&uri));
                    return Some(diagnostics_notification(&uri, &diags));
                }
                None
            }
            "textDocument/didClose" => {
                if let Some(uri) = get_uri() {
                    self.documents.remove(&uri);
                    return Some(diagnostics_notification(&uri, &[]));
                }
                None
            }
            "textDocument/completion" => {
                let id = id_raw.unwrap_or_else(|| "1".to_string());
                let uri = get_uri().unwrap_or_default();
                let content = self.documents.get(&uri).cloned().unwrap_or_default();
                Some(format!(
                    "{{\"jsonrpc\":\"2.0\",\"id\":{},\"result\":{}}}",
                    id,
                    self.completions_json(&content)
                ))
            }
            "textDocument/hover" => {
                let id = id_raw.unwrap_or_else(|| "1".to_string());
                let uri = get_uri().unwrap_or_default();
                let pos = params.and_then(|p| p.get("position"));
                let line = pos.and_then(|p| p.get_usize("line")).unwrap_or(0);
                let ch = pos.and_then(|p| p.get_usize("character")).unwrap_or(0);
                let content = self.documents.get(&uri).cloned().unwrap_or_default();
                Some(format!(
                    "{{\"jsonrpc\":\"2.0\",\"id\":{},\"result\":{}}}",
                    id,
                    self.hover_json(&content, line, ch)
                ))
            }
            "textDocument/semanticTokens/full" => {
                let id = id_raw.unwrap_or_else(|| "1".to_string());
                let uri = get_uri().unwrap_or_default();
                let content = self.documents.get(&uri).cloned().unwrap_or_default();
                let toks: Vec<String> = self.semantic_tokens(&content).into_iter().map(|n| n.to_string()).collect();
                Some(format!(
                    "{{\"jsonrpc\":\"2.0\",\"id\":{},\"result\":{{\"data\":[{}]}}}}",
                    id,
                    toks.join(",")
                ))
            }
            "textDocument/formatting" => {
                let id = id_raw.unwrap_or_else(|| "1".to_string());
                let uri = get_uri().unwrap_or_default();
                let content = self.documents.get(&uri).cloned().unwrap_or_default();
                let formatted = crate::fmt::format_source(&content);
                let line_count = content.lines().count() + 1;
                Some(format!(
                    "{{\"jsonrpc\":\"2.0\",\"id\":{},\"result\":[{{\"range\":{{\"start\":{{\"line\":0,\"character\":0}},\"end\":{{\"line\":{},\"character\":0}}}},\"newText\":{}}}]}}",
                    id,
                    line_count,
                    json_escape(&formatted)
                ))
            }
            "textDocument/definition" => {
                let id = id_raw.unwrap_or_else(|| "1".to_string());
                let uri = get_uri().unwrap_or_default();
                let pos = params.and_then(|p| p.get("position"));
                let line = pos.and_then(|p| p.get_usize("line")).unwrap_or(0);
                let ch = pos.and_then(|p| p.get_usize("character")).unwrap_or(0);
                let content = self.documents.get(&uri).cloned().unwrap_or_default();
                let word = word_at(&content, line, ch);
                let locs = self.extract_symbol_locations(&content);
                let found = locs.into_iter().find(|(n, _, _, _, _)| n == &word);
                let res = match found {
                    Some((_, _, l0, c0, len)) => format!(
                        "{{\"uri\":{},\"range\":{{\"start\":{{\"line\":{},\"character\":{}}},\"end\":{{\"line\":{},\"character\":{}}}}}}}",
                        json_escape(&uri),
                        l0,
                        c0,
                        l0,
                        c0 + len
                    ),
                    None => "null".to_string(),
                };
                Some(format!("{{\"jsonrpc\":\"2.0\",\"id\":{},\"result\":{}}}", id, res))
            }
            "textDocument/documentSymbol" => {
                let id = id_raw.unwrap_or_else(|| "1".to_string());
                let uri = get_uri().unwrap_or_default();
                let content = self.documents.get(&uri).cloned().unwrap_or_default();
                let syms: Vec<String> = self
                    .extract_symbol_locations(&content)
                    .into_iter()
                    .map(|(name, kind, l0, c0, len)| {
                        format!(
                            "{{\"name\":{},\"kind\":{},\"range\":{{\"start\":{{\"line\":{},\"character\":{}}},\"end\":{{\"line\":{},\"character\":{}}}}},\"selectionRange\":{{\"start\":{{\"line\":{},\"character\":{}}},\"end\":{{\"line\":{},\"character\":{}}}}}}}",
                            json_escape(&name),
                            kind,
                            l0, c0, l0, c0 + len,
                            l0, c0, l0, c0 + len
                        )
                    })
                    .collect();
                Some(format!("{{\"jsonrpc\":\"2.0\",\"id\":{},\"result\":[{}]}}", id, syms.join(",")))
            }
            "shutdown" => {
                id_raw.map(|id| format!("{{\"jsonrpc\":\"2.0\",\"id\":{},\"result\":null}}", id))
            }
            "exit" => {
                self.running = false;
                None
            }
            _ => id_raw.map(|id| {
                format!(
                    "{{\"jsonrpc\":\"2.0\",\"id\":{},\"error\":{{\"code\":-32601,\"message\":\"Method not found\"}}}}",
                    id
                )
            }),
        }
    }

    pub fn run(&mut self) {
        let stdin = io::stdin();
        let mut lock = stdin.lock();
        let mut stdout = io::stdout();

        while self.running {
            let mut content_length: Option<usize> = None;
            loop {
                let mut line = String::new();
                match lock.read_line(&mut line) {
                    Ok(0) | Err(_) => return,
                    Ok(_) => {}
                }
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    break;
                }
                if let Some((k, v)) = trimmed.split_once(':') {
                    if k.trim().eq_ignore_ascii_case("content-length") {
                        content_length = v.trim().parse().ok();
                    }
                }
            }
            let Some(len) = content_length else { return };
            if len > 16 * 1024 * 1024 {
                return;
            }
            let mut buf = vec![0u8; len];
            if lock.read_exact(&mut buf).is_err() {
                return;
            }
            let payload = String::from_utf8_lossy(&buf);
            if let Some(resp) = self.handle_message(&payload) {
                let bytes = resp.as_bytes();
                let _ = write!(stdout, "Content-Length: {}\r\n\r\n{}", bytes.len(), resp);
                let _ = stdout.flush();
            }
        }
    }
}

fn diagnostics_notification(uri: &str, diags: &[(usize, usize, String)]) -> String {
    let items: Vec<String> = diags
        .iter()
        .map(|(l, c, m)| {
            format!(
                "{{\"range\":{{\"start\":{{\"line\":{},\"character\":{}}},\"end\":{{\"line\":{},\"character\":{}}}}},\"message\":{},\"severity\":1,\"source\":\"vyom\"}}",
                l, c, l, c + 10, json_escape(m)
            )
        })
        .collect();
    format!(
        "{{\"jsonrpc\":\"2.0\",\"method\":\"textDocument/publishDiagnostics\",\"params\":{{\"uri\":{},\"diagnostics\":[{}]}}}}",
        json_escape(uri),
        items.join(",")
    )
}

fn extract_line_col(msg: &str) -> (usize, usize) {
    let mut line = 0usize;
    let mut col = 0usize;
    if let Some(pos) = msg.find("line ") {
        let rest = &msg[pos + 5..];
        let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
        if let Ok(n) = digits.parse::<usize>() {
            line = n.saturating_sub(1);
        }
    }
    if let Some(pos) = msg.find("col ") {
        let rest = &msg[pos + 4..];
        let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
        if let Ok(n) = digits.parse::<usize>() {
            col = n.saturating_sub(1);
        }
    }
    (line, col)
}

fn word_at(content: &str, line: usize, character: usize) -> String {
    let Some(text) = content.lines().nth(line) else {
        return String::new();
    };
    let chars: Vec<char> = text.chars().collect();
    if chars.is_empty() {
        return String::new();
    }
    let mut idx = character.min(chars.len() - 1);
    if !(chars[idx].is_alphanumeric() || chars[idx] == '_') && idx > 0 {
        idx -= 1;
    }
    if !(chars[idx].is_alphanumeric() || chars[idx] == '_') {
        return String::new();
    }
    let mut start = idx;
    while start > 0 && (chars[start - 1].is_alphanumeric() || chars[start - 1] == '_') {
        start -= 1;
    }
    let mut end = idx + 1;
    while end < chars.len() && (chars[end].is_alphanumeric() || chars[end] == '_') {
        end += 1;
    }
    chars[start..end].iter().collect()
}

#[derive(Debug, Clone)]
enum JsonVal {
    Null,
    Bool(#[allow(dead_code)] bool),
    Num(f64),
    Str(String),
    Arr(Vec<JsonVal>),
    Obj(HashMap<String, JsonVal>),
}

impl JsonVal {
    fn get(&self, key: &str) -> Option<&JsonVal> {
        match self {
            JsonVal::Obj(m) => m.get(key),
            _ => None,
        }
    }
    fn get_str(&self, key: &str) -> Option<String> {
        match self.get(key) {
            Some(JsonVal::Str(s)) => Some(s.clone()),
            _ => None,
        }
    }
    fn get_usize(&self, key: &str) -> Option<usize> {
        match self.get(key) {
            Some(JsonVal::Num(n)) if *n >= 0.0 => Some(*n as usize),
            _ => None,
        }
    }
    fn as_arr(&self) -> Option<&[JsonVal]> {
        match self {
            JsonVal::Arr(a) => Some(a),
            _ => None,
        }
    }
    fn get_id_json(&self) -> Option<String> {
        match self.get("id") {
            Some(JsonVal::Num(n)) => Some((*n as i64).to_string()),
            Some(JsonVal::Str(s)) => Some(json_escape(s)),
            _ => None,
        }
    }
}

fn parse_json(s: &str) -> Result<JsonVal, ()> {
    let chars: Vec<char> = s.chars().collect();
    let mut pos = 0usize;
    fn skip(c: &[char], p: &mut usize) {
        while *p < c.len() && c[*p].is_whitespace() {
            *p += 1;
        }
    }
    fn p_str(c: &[char], p: &mut usize) -> Result<String, ()> {
        if *p >= c.len() || c[*p] != '"' {
            return Err(());
        }
        *p += 1;
        let mut out = String::new();
        while *p < c.len() {
            let ch = c[*p];
            *p += 1;
            if ch == '"' {
                return Ok(out);
            }
            if ch == '\\' {
                if *p >= c.len() {
                    return Err(());
                }
                let esc = c[*p];
                *p += 1;
                match esc {
                    '"' => out.push('"'),
                    '\\' => out.push('\\'),
                    '/' => out.push('/'),
                    'n' => out.push('\n'),
                    'r' => out.push('\r'),
                    't' => out.push('\t'),
                    'b' => out.push('\x08'),
                    'f' => out.push('\x0c'),
                    'u' => {
                        if *p + 4 > c.len() {
                            return Err(());
                        }
                        let hex: String = c[*p..*p + 4].iter().collect();
                        *p += 4;
                        let code = u32::from_str_radix(&hex, 16).map_err(|_| ())?;
                        if let Some(uc) = char::from_u32(code) {
                            out.push(uc);
                        } else {
                            return Err(());
                        }
                    }
                    o => out.push(o),
                }
            } else {
                out.push(ch);
            }
        }
        Err(())
    }
    fn p_val(c: &[char], p: &mut usize) -> Result<JsonVal, ()> {
        skip(c, p);
        if *p >= c.len() {
            return Err(());
        }
        match c[*p] {
            '"' => Ok(JsonVal::Str(p_str(c, p)?)),
            '{' => {
                *p += 1;
                skip(c, p);
                let mut m = HashMap::new();
                if *p < c.len() && c[*p] == '}' {
                    *p += 1;
                    return Ok(JsonVal::Obj(m));
                }
                loop {
                    skip(c, p);
                    let k = p_str(c, p)?;
                    skip(c, p);
                    if *p >= c.len() || c[*p] != ':' {
                        return Err(());
                    }
                    *p += 1;
                    let v = p_val(c, p)?;
                    m.insert(k, v);
                    skip(c, p);
                    if *p < c.len() && c[*p] == ',' {
                        *p += 1;
                        continue;
                    }
                    if *p < c.len() && c[*p] == '}' {
                        *p += 1;
                        break;
                    }
                    return Err(());
                }
                Ok(JsonVal::Obj(m))
            }
            '[' => {
                *p += 1;
                skip(c, p);
                let mut a = Vec::new();
                if *p < c.len() && c[*p] == ']' {
                    *p += 1;
                    return Ok(JsonVal::Arr(a));
                }
                loop {
                    a.push(p_val(c, p)?);
                    skip(c, p);
                    if *p < c.len() && c[*p] == ',' {
                        *p += 1;
                        continue;
                    }
                    if *p < c.len() && c[*p] == ']' {
                        *p += 1;
                        break;
                    }
                    return Err(());
                }
                Ok(JsonVal::Arr(a))
            }
            't' if c[*p..].starts_with(&['t', 'r', 'u', 'e']) => {
                *p += 4;
                Ok(JsonVal::Bool(true))
            }
            'f' if c[*p..].starts_with(&['f', 'a', 'l', 's', 'e']) => {
                *p += 5;
                Ok(JsonVal::Bool(false))
            }
            'n' if c[*p..].starts_with(&['n', 'u', 'l', 'l']) => {
                *p += 4;
                Ok(JsonVal::Null)
            }
            ch if ch == '-' || ch.is_ascii_digit() => {
                let start = *p;
                if c[*p] == '-' {
                    *p += 1;
                }
                while *p < c.len() && (c[*p].is_ascii_digit() || c[*p] == '.') {
                    *p += 1;
                }
                if *p < c.len() && (c[*p] == 'e' || c[*p] == 'E') {
                    *p += 1;
                    if *p < c.len() && (c[*p] == '+' || c[*p] == '-') {
                        *p += 1;
                    }
                    while *p < c.len() && c[*p].is_ascii_digit() {
                        *p += 1;
                    }
                }
                let s: String = c[start..*p].iter().collect();
                s.parse::<f64>().map(JsonVal::Num).map_err(|_| ())
            }
            _ => Err(()),
        }
    }
    p_val(&chars, &mut pos)
}
