use std::env;
use std::fs;
use std::io::{self, Read};
use std::process;
use std::time::Instant;

use vyom::ast;
use vyom::compiler::Compiler;
use vyom::lexer::Lexer;
use vyom::line_editor::LineEditor;
use vyom::lsp::{self, json_escape};
use vyom::parser::Parser;
use vyom::type_checker::TypeChecker;
use vyom::vm::VM;

fn run_source_str(src: &str, name: &str, vm: &mut VM, print_stats: bool) -> Result<(), String> {
    let t_total = Instant::now();

    let t0 = Instant::now();
    let tokens = Lexer::new(src).lex().map_err(|e| format!("Lexer error: {}", e))?;
    let lex_s = t0.elapsed().as_secs_f64();

    let t0 = Instant::now();
    let ast = Parser::new(tokens).parse().map_err(|e| format!("Parse error: {}", e))?;
    let parse_s = t0.elapsed().as_secs_f64();

    let mut tc = TypeChecker::new();
    tc.base_dir = vm.base_dir.clone();
    tc.check(&ast).map_err(|e| format!("Type error: {}", e))?;

    let t0 = Instant::now();
    let code = Compiler::compile_module(&ast, name).map_err(|e| format!("Compile error: {}", e))?;
    let compile_s = t0.elapsed().as_secs_f64();

    if print_stats {
        println!("Compiled module: {}", code.name);
        println!("  consts: {}", code.consts.len());
        println!("  instructions: {}", code.instructions.len());
        println!("  nlocals: {}, argcount: {}", code.nlocals, code.argcount);
        println!("[Rust VM] Running compiled code for {} ...", name);
    }

    vm.last_trace.clear();
    let t0 = Instant::now();
    let res = vm.run_code(&code).map_err(|e| {
        if vm.last_trace.len() > 1 {
            format!("[Rust VM ERROR] {}\nStack trace: {}", e, vm.last_trace.join(" -> "))
        } else {
            format!("[Rust VM ERROR] {}", e)
        }
    })?;
    let vm_s = t0.elapsed().as_secs_f64();

    if print_stats {
        let total_s = t_total.elapsed().as_secs_f64();
        println!("[Rust VM] Completed. Result: {}", res.to_repr());
        println!("\nTiming summary:");
        println!("  lex      : {:.6}s", lex_s);
        println!("  parse    : {:.6}s", parse_s);
        println!("  compile  : {:.6}s", compile_s);
        println!("  vm       : {:.6}s", vm_s);
        println!("  total    : {:.6}s", total_s);
    }

    Ok(())
}

fn run_repl() {
    let mut vm = VM::new();
    let mut editor = LineEditor::new();
    println!("Vyom REPL (Rust VM) — type 'help', 'quit', or Ctrl-D to exit");
    let mut buf = String::new();
    let mut depth: i32 = 0;

    loop {
        let prompt = if buf.is_empty() { "vyom> " } else { "... " };
        let line = match editor.read_line(prompt) {
            Ok(Some(l)) => l,
            Ok(None) => break,
            Err(e) => {
                eprintln!("Read error: {}", e);
                break;
            }
        };

        let trimmed = line.trim();
        if buf.is_empty() && (trimmed == "quit" || trimmed == "exit") {
            break;
        }
        if buf.is_empty() && trimmed.is_empty() {
            continue;
        }
        editor.add_history(trimmed);
        if buf.is_empty() && trimmed == "help" {
            println!("REPL commands:");
            println!("  help              show this help");
            println!("  .load <file>      load and re-run a .vyom file");
            println!("  .run <file>       alias for .load");
            println!("  quit / exit       exit the REPL");
            continue;
        }
        if buf.is_empty() && (trimmed.starts_with(".load ") || trimmed.starts_with(".run ")) {
            let path = trimmed.split_once(' ').map(|(_, p)| p.trim()).unwrap_or("");
            let path = path.trim_matches('"').trim_matches('\'');
            match fs::read_to_string(path) {
                Ok(file_src) => {
                    if let Err(e) = run_source_str(&file_src, path, &mut vm, false) {
                        eprintln!("{}", e);
                    }
                }
                Err(e) => eprintln!("Failed to read '{}': {}", path, e),
            }
            continue;
        }

        for ch in line.chars() {
            match ch {
                '{' | '(' | '[' => depth += 1,
                '}' | ')' | ']' => depth -= 1,
                _ => {}
            }
        }
        buf.push_str(&line);
        if depth > 0 {
            continue;
        }
        depth = 0;
        let src = std::mem::take(&mut buf);
        if src.trim().is_empty() {
            continue;
        }
        if let Err(e) = run_source_str(&src, "<repl>", &mut vm, false) {
            eprintln!("{}", e);
        }
    }
    editor.save_history();
}

fn run_lsp_info(src: &str) {
    let mut tokens_json = Vec::new();
    let mut diags_json = Vec::new();
    let mut funcs_json = Vec::new();
    let mut vars_json = Vec::new();

    match Lexer::new(src).lex() {
        Err(e) => {
            diags_json.push(format!("{{\"message\":{},\"line\":0,\"col\":0}}", json_escape(&e)));
        }
        Ok(tokens) => {
            for t in &tokens {
                tokens_json.push(format!(
                    "{{\"type\":{},\"lexeme\":{},\"line\":{},\"col\":{}}}",
                    json_escape(&format!("{:?}", t.ty)),
                    json_escape(&t.lexeme),
                    t.lineno,
                    t.col
                ));
            }
            match Parser::new(tokens).parse() {
                Err(e) => {
                    diags_json.push(format!("{{\"message\":{},\"line\":0,\"col\":0}}", json_escape(&e)));
                }
                Ok(stmts) => {
                    for s in &stmts {
                        match s {
                            ast::Stmt::FunctionStmt {
                                name,
                                params,
                                param_types,
                                return_type,
                                ..
                            } => {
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
                                let rstr = return_type
                                    .as_ref()
                                    .map(|r| format!(": {}", r))
                                    .unwrap_or_default();
                                let sig = format!("fn {}({}){}", name, pstr.join(", "), rstr);
                                funcs_json.push(format!("{}:{}", json_escape(name), json_escape(&sig)));
                            }
                            ast::Stmt::LetStmt {
                                name,
                                is_const,
                                type_ann,
                                ..
                            } => {
                                let kind = if *is_const { "const" } else { "var" };
                                let tstr = type_ann
                                    .as_ref()
                                    .map(|t| format!(": {}", t))
                                    .unwrap_or_default();
                                let sig = format!("{} {}{}", kind, name, tstr);
                                vars_json.push(format!("{}:{}", json_escape(name), json_escape(&sig)));
                            }
                            _ => {}
                        }
                    }
                    if let Err(e) = TypeChecker::new().check(&stmts) {
                        diags_json.push(format!("{{\"message\":{},\"line\":0,\"col\":0}}", json_escape(&e)));
                    }
                }
            }
        }
    }

    println!(
        "{{\"tokens\":[{}],\"diagnostics\":[{}],\"funcs\":{{{}}},\"vars\":{{{}}}}}",
        tokens_json.join(","),
        diags_json.join(","),
        funcs_json.join(","),
        vars_json.join(",")
    );
}

fn find_gui_ide_script() -> Option<std::path::PathBuf> {
    if let Ok(p) = env::var("VYOM_IDE_PATH") {
        let pb = std::path::PathBuf::from(p);
        if pb.is_file() {
            return Some(pb);
        }
    }
    let mut candidates = Vec::new();
    if let Ok(exe) = env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("ide/vyom_ide.py"));
            candidates.push(dir.join("../share/vyom/ide/vyom_ide.py"));
            candidates.push(dir.join("../../ide/vyom_ide.py"));
        }
    }
    if let Ok(cwd) = env::current_dir() {
        candidates.push(cwd.join("ide/vyom_ide.py"));
    }
    if let Ok(home) = env::var("HOME") {
        candidates.push(std::path::PathBuf::from(home).join(".local/share/vyom/ide/vyom_ide.py"));
    }
    candidates.into_iter().find(|p| p.is_file())
}

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() < 2 {
        run_repl();
        return;
    }

    match args[1].as_str() {
        "--help" | "-h" | "help" => {
            println!("Vyom Programming Language v1.0.0\n");
            println!("Usage:");
            println!("  vyom [run] <file.vyom>     Compile and run a Vyom program");
            println!("  vyom ide [file|dir]        Launch Vyom Desktop IDE (--tui for terminal)");
            println!("  vyom repl | -i             Start interactive REPL");
            println!("  vyom lsp                   Start Language Server Protocol server");
            println!("  vyom fmt <file.vyom>       Format a Vyom source file");
            println!("  vyom tokens <file.vyom>    Print lexer tokens");
            println!("  vyom ast <file.vyom>       Print parsed AST");
            println!("  vyom bytecode <file.vyom>  Print compiled VM bytecode");
            println!("  vyom --version | -V        Print version");
            println!("  vyom --help | -h           Show this help");
            return;
        }
        "--version" | "-V" => {
            println!("1.0.0");
            return;
        }
        "repl" | "--repl" | "-i" => {
            run_repl();
            return;
        }
        "ide" | "--ide" => {
            if args.get(2).map(|s| s.as_str()) == Some("--tui") {
                let file = args.get(3).map(|s| s.as_str());
                vyom::ide::run_ide(file);
                return;
            }
            let target = args.get(2).map(|s| s.as_str());
            let has_display =
                env::var_os("DISPLAY").is_some() || env::var_os("WAYLAND_DISPLAY").is_some();
            if has_display {
                if let Some(script) = find_gui_ide_script() {
                    let mut cmd = std::process::Command::new("python3");
                    cmd.arg(&script);
                    if let Some(t) = target {
                        cmd.arg(t);
                    }
                    if let Ok(exe) = env::current_exe() {
                        cmd.env("VYOM_BIN", exe);
                    }
                    #[cfg(unix)]
                    {
                        use std::os::unix::process::CommandExt;
                        let err = cmd.exec();
                        eprintln!("Failed to launch Vyom Desktop IDE: {err}");
                    }
                    #[cfg(not(unix))]
                    match cmd.status() {
                        Ok(status) => std::process::exit(status.code().unwrap_or(0)),
                        Err(e) => eprintln!("Failed to launch Vyom Desktop IDE: {e}"),
                    }
                }
            }
            vyom::ide::run_ide(target);
            return;
        }
        "lsp" | "--lsp" => {
            lsp::LspServer::new().run();
            return;
        }
        "fmt" => {
            let Some(path) = args.get(2) else {
                eprintln!("Usage: vyom fmt <file.vyom>");
                process::exit(1);
            };
            if path == "--stdin" {
                let mut src = String::new();
                if let Err(e) = io::stdin().read_to_string(&mut src) {
                    eprintln!("Failed to read stdin: {}", e);
                    process::exit(2);
                }
                print!("{}", vyom::fmt::format_source(&src));
                return;
            }
            let src = match fs::read_to_string(path) {
                Ok(s) => s,
                Err(e) => {
                    eprintln!("Failed to read '{}': {}", path, e);
                    process::exit(2);
                }
            };
            let formatted = vyom::fmt::format_source(&src);
            if let Err(e) = fs::write(path, formatted) {
                eprintln!("Failed to write '{}': {}", path, e);
                process::exit(2);
            }
            println!("Formatted {}", path);
            return;
        }
        "tokens" | "ast" | "bytecode" => {
            let cmd = args[1].as_str();
            let Some(path) = args.get(2) else {
                eprintln!("Usage: vyom {} <file.vyom>", cmd);
                process::exit(1);
            };
            let src = if path == "--stdin" {
                let mut buf = String::new();
                if let Err(e) = io::stdin().read_to_string(&mut buf) {
                    eprintln!("Failed to read stdin: {}", e);
                    process::exit(2);
                }
                buf
            } else {
                match fs::read_to_string(path) {
                    Ok(s) => s,
                    Err(e) => {
                        eprintln!("Failed to read '{}': {}", path, e);
                        process::exit(2);
                    }
                }
            };
            let tokens = match Lexer::new(&src).lex() {
                Ok(t) => t,
                Err(e) => {
                    eprintln!("Lexer error: {}", e);
                    process::exit(1);
                }
            };
            if cmd == "tokens" {
                for t in &tokens {
                    println!("{:?} {:?} (line {}, col {})", t.ty, t.lexeme, t.lineno, t.col);
                }
                return;
            }
            let stmts = match Parser::new(tokens).parse() {
                Ok(a) => a,
                Err(e) => {
                    eprintln!("Parse error: {}", e);
                    process::exit(1);
                }
            };
            if cmd == "ast" {
                for s in &stmts {
                    println!("{:#?}", s);
                }
                return;
            }
            match Compiler::compile_module(&stmts, path) {
                Ok(code) => {
                    for (i, op) in code.instructions.iter().enumerate() {
                        println!("{:04}: {:?}", i, op);
                    }
                }
                Err(e) => {
                    eprintln!("Compile error: {}", e);
                    process::exit(1);
                }
            }
            return;
        }
        "--lsp-info" => {
            let mut src = String::new();
            if let Err(e) = io::stdin().read_to_string(&mut src) {
                eprintln!("Failed to read stdin: {}", e);
                process::exit(2);
            }
            run_lsp_info(&src);
            return;
        }
        "debug" => {
            let Some(path) = args.get(2) else {
                eprintln!("Usage: vyom debug <file.vyom> [--bp 1,2] [--stop-on-entry]");
                process::exit(1);
            };
            let mut bps = std::collections::HashSet::new();
            let mut stop_on_entry = false;
            let mut i = 3;
            while i < args.len() {
                match args[i].as_str() {
                    "--bp" => {
                        if let Some(list) = args.get(i + 1) {
                            for part in list.split(',') {
                                if let Ok(ln) = part.trim().parse::<usize>() {
                                    bps.insert(ln);
                                }
                            }
                        }
                        i += 2;
                    }
                    "--stop-on-entry" => {
                        stop_on_entry = true;
                        i += 1;
                    }
                    _ => i += 1,
                }
            }
            let src = match fs::read_to_string(path) {
                Ok(s) => s,
                Err(e) => {
                    eprintln!("Failed to read '{}': {}", path, e);
                    process::exit(2);
                }
            };
            let mut vm = VM::new();
            if let Some(parent) = std::path::Path::new(path).parent() {
                if !parent.as_os_str().is_empty() {
                    vm.base_dir = parent.to_path_buf();
                }
            }
            vm.enable_debug(bps, stop_on_entry);
            if let Err(e) = run_source_str(&src, path, &mut vm, false) {
                eprintln!("{}", e);
                process::exit(1);
            }
            return;
        }
        "--stdin" => {
            let mut src = String::new();
            if let Err(e) = io::stdin().read_to_string(&mut src) {
                eprintln!("Failed to read stdin: {}", e);
                process::exit(2);
            }
            let name = args.get(2).map(|s| s.as_str()).unwrap_or("<string>");
            let mut vm = VM::new();
            if let Err(e) = run_source_str(&src, name, &mut vm, false) {
                eprintln!("{}", e);
                process::exit(1);
            }
            return;
        }
        "run" => {
            let Some(path) = args.get(2) else {
                eprintln!("Usage: vyom run <file.vyom>");
                process::exit(1);
            };
            run_file_cli(path);
            return;
        }
        path => {
            run_file_cli(path);
            return;
        }
    }
}

fn run_file_cli(path: &str) {
    if !path.to_lowercase().ends_with(".vyom") {
        eprintln!("Error: Only .vyom files are supported. Received '{}'.", path);
        process::exit(2);
    }
    let src = match fs::read_to_string(path) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("Failed to read '{}': {}", path, e);
            process::exit(2);
        }
    };
    let mut vm = VM::new();
    if let Some(parent) = std::path::Path::new(path).parent() {
        if !parent.as_os_str().is_empty() {
            vm.base_dir = parent.to_path_buf();
        }
    }
    if let Err(e) = run_source_str(&src, path, &mut vm, true) {
        eprintln!("{}", e);
        process::exit(3);
    }
}

