# Chapter 8: Tooling and How Vyom Works

## Built-in Developer Tools

Vyom ships with everything you need in a single binary:

- **Formatter (`vyom fmt <file.vyom>`)**: Automatically formats your code with clean 4-space indentation.
- **Test Runner (`vyom test`)**: Discovers and runs all `.vyom` test files in `tests/`.
- **Terminal IDE (`vyom ide [file.vyom]`)**: A lightweight terminal editor with live diagnostics.
- **LSP (`vyom lsp`)**: Powers the **Vyom VS Code extension** (`vscode-vyom`) with syntax highlighting, diagnostics, hover info, and go-to-definition.

## How Vyom Works Under the Hood

If you're studying **Compilers** or **Programming Languages** in college, Vyom is a great codebase to read because it's clean and written in pure Rust.

Every Vyom program goes through 5 stages:

1. **Lexer (`src/lexer.rs`)**: Turns raw source text into a stream of tokens (`fn`, `Ident`, `Int`, `;`, etc.).
2. **Parser (`src/parser.rs`)**: Turns tokens into an **Abstract Syntax Tree (AST)** (`src/ast.rs`).
3. **Type Checker (`src/type_checker.rs`)**: Walks the AST to verify type annotations (`int`, `string`, `class`, etc.) before execution.
4. **Compiler (`src/compiler.rs`)**: Compiles the AST into **bytecode** instructions (`Op::LoadConst`, `Op::Add`, `Op::Call`, etc.) and resolves closures/upvalues.
5. **Virtual Machine (`src/vm.rs`)**: A stack-based VM that executes the bytecode, manages call frames, handles `try/catch` unwinding, and runs built-in functions.

## Where to Go Next
- Read the example programs in `examples/` to see every feature in action.
- Run `cargo test` in the repository to see how the language test suite is structured.
- Try building a small project in Vyom—like a calculator, a todo CLI, or a text-based game!
