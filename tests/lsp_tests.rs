use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use vyom::lsp::LspServer;

fn vyom_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join("release")
        .join(if cfg!(windows) { "vyom.exe" } else { "vyom" })
}

#[test]
fn test_lsp_diagnostics_and_features() {
    let mut srv = LspServer::new();

    let init = srv
        .handle_message(r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#)
        .unwrap();
    assert!(init.contains("completionProvider"));
    assert!(init.contains("hoverProvider"));
    assert!(init.contains("semanticTokensProvider"));

    let open = srv
        .handle_message(
            r#"{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":"test://a.vyom","text":"fn add(a: int, b: int): int { give a + b; }\nshow(add(1, 2));"}}}"#,
        )
        .unwrap();
    assert!(open.contains("\"diagnostics\":[]"));

    let comp = srv
        .handle_message(
            r#"{"jsonrpc":"2.0","id":2,"method":"textDocument/completion","params":{"textDocument":{"uri":"test://a.vyom"}}}"#,
        )
        .unwrap();
    assert!(comp.contains("\"add\""));
    assert!(comp.contains("\"fn\""));
    assert!(comp.contains("\"show\""));

    let hover = srv
        .handle_message(
            r#"{"jsonrpc":"2.0","id":3,"method":"textDocument/hover","params":{"textDocument":{"uri":"test://a.vyom"},"position":{"line":0,"character":4}}}"#,
        )
        .unwrap();
    assert!(hover.contains("fn add(a: int, b: int): int"));

    let sem = srv
        .handle_message(
            r#"{"jsonrpc":"2.0","id":4,"method":"textDocument/semanticTokens/full","params":{"textDocument":{"uri":"test://a.vyom"}}}"#,
        )
        .unwrap();
    assert!(sem.contains("\"data\":["));

    let fmt = srv
        .handle_message(
            r#"{"jsonrpc":"2.0","id":5,"method":"textDocument/formatting","params":{"textDocument":{"uri":"test://a.vyom"}}}"#,
        )
        .unwrap();
    assert!(fmt.contains("newText"));

    let def = srv
        .handle_message(
            r#"{"jsonrpc":"2.0","id":6,"method":"textDocument/definition","params":{"textDocument":{"uri":"test://a.vyom"},"position":{"line":1,"character":6}}}"#,
        )
        .unwrap();
    assert!(def.contains("\"line\":0"));

    let syms = srv
        .handle_message(
            r#"{"jsonrpc":"2.0","id":7,"method":"textDocument/documentSymbol","params":{"textDocument":{"uri":"test://a.vyom"}}}"#,
        )
        .unwrap();
    assert!(syms.contains("\"name\":\"add\""));

    let bad = srv.analyze_content("var x: int = 'bad';");
    assert_eq!(bad.len(), 1);
    assert!(bad[0].2.contains("Type mismatch"));
}

#[test]
fn test_lsp_stdio_framing() {
    let bin = vyom_bin();
    fn frame(s: &str) -> Vec<u8> {
        format!("Content-Length: {}\r\n\r\n{}", s.len(), s).into_bytes()
    }
    let mut input = Vec::new();
    input.extend(frame(r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#));
    input.extend(frame(r#"{"jsonrpc":"2.0","id":2,"method":"shutdown","params":{}}"#));
    input.extend(frame(r#"{"jsonrpc":"2.0","method":"exit"}"#));

    let mut child = Command::new(&bin)
        .arg("lsp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.as_mut().unwrap().write_all(&input).unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("completionProvider"));
    assert!(stdout.contains("\"id\":2"));
}
