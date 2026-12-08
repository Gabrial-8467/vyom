# Vyom Programming Language Charter

## Mission Statement

Vyom is a modern, high-performance programming language written in **100% pure Rust**, designed to combine clean, intuitive syntax with object-oriented programming, expressive pattern matching, optional static typing, and fast bytecode VM execution.

## Architecture Overview

### Core Design Principles

1. **Simplicity First**: Clean, readable syntax (`var`/`const`, `fn`/`give`, `when`/`else`, `show`).
2. **Native Performance**: Entire toolchain (lexer, parser, type checker, bytecode compiler, stack VM, REPL, and LSP) implemented in zero-dependency Rust.
3. **Safety Through Types**: Optional static type annotations checked at compile time and enforced at runtime.
4. **Expressive Power**: Full OOP (`class`, `extends`, `implements`, `interface`, `abstract`, `static`, `public`/`private`/`protected`) and native pattern matching (`match`/`case`/`when` guards/`is`).
5. **Developer Experience**: Built-in REPL and Language Server Protocol (`vyom lsp`).

### Implementation Components (`src/`)

1. **Lexer** (`src/lexer.rs`): Tokenizes Vyom source with line/column tracking, comments (`//`, `/* ... */`), strings, and numbers.
2. **AST** (`src/ast.rs`): Expressions, statements, patterns, classes, and interfaces.
3. **Parser** (`src/parser.rs`): Recursive-descent parser building the AST.
4. **Type Checker** (`src/type_checker.rs`): Static type inference, `for`-loop `int`/`number` inference, function signature validation, interface/abstract contract checks.
5. **Compiler** (`src/compiler.rs`): Bytecode compiler with AST-level constant folding, lexical closure upvalues (`Cell`), `const` enforcement, and OOP class/method compilation.
6. **Virtual Machine** (`src/vm.rs`): Stack-based VM with shared value stack, `Cell` closures, exception unwinding (`try`/`catch`/`throw`), pattern matching, OOP dispatch & visibility checks, and built-in functions.
7. **LSP Server** (`src/lsp.rs`): JSON-RPC 2.0 stdio LSP server for diagnostics, auto-completion, hover, and semantic tokens.
8. **CLI & REPL** (`src/main.rs`): Unified `vyom` binary (`run`, `repl`, `lsp`, `--version`).

## Quality Assurance

- **Integration Tests**: `cargo test` runs `tests/language_tests.rs` (15 tests) and `tests/lsp_tests.rs` (2 tests) — **17/17 passing**.
- **Example Programs**: All **14/14** `.vyom` programs in `examples/` execute end-to-end on the Rust VM.
