<p align="center">
<img src="assets/vyomm.png" alt="Vyom Logo" width="420">
</p>

# Vyom Programming Language

A fast, modern, expressive programming language written **100% in Rust** with clean syntax, full object-oriented programming, advanced pattern matching, optional typing, and a built-in LSP server.

## Features

- **Pure-Rust Compiler & Stack VM**: Zero external crate dependencies; sub-millisecond lexing, parsing, compilation, and execution.
- **Full Object-Oriented Programming (OOP)**:
  - `class`, `init` constructors, `new ClassName(...)` / `ClassName(...)`
  - `this` and `super`, single inheritance (`extends`), method overriding
  - `interface` and `implements`
  - `abstract class` and `abstract fn`
  - `static var`, `static const`, `static fn`
  - `public`, `private`, and `protected` access modifiers
- **Advanced Pattern Matching**: `match` / `case` with `when` guards, `|` OR patterns, destructuring (lists, tuples, dicts), type patterns, and the `expr is pattern` operator.
- **Optional Type System**: Static type checking and runtime type enforcement (`int`, `float`, `number`, `string`, `bool`, `list`, `tuple`, `dict`, `set`, `array`, `any`, and `|` union types).
- **First-Class Functions & Closures**: Lexical closures capturing outer variables (including loop, `catch`, and `match` variables).
- **Error Handling**: `try` / `catch` / `throw` exception unwinding across function calls.
- **Collections**: Lists `[1, 2, 3]`, Tuples `(1, 2)`, Dicts `{key: value}`, Sets `set{1, 2}` / `{1, 2}`, and Fixed Arrays `array[5]`.
- **Built-in Tooling**: Interactive REPL (`vyom repl`) and Language Server Protocol (`vyom lsp`).

## Building & Running

Requires Rust (`rustc` / `cargo`):

```bash
git clone https://github.com/Gabrial-8467/vyom.git
cd vyom

# Build optimized release binary
cargo build --release

# Install via Installer:
# - Linux / macOS:
./installer/install.sh
# - Windows (builds dist/vyom-setup-x64.exe using Inno Setup 6):
#   powershell -ExecutionPolicy Bypass -File .\scripts\build_setup.ps1
# - Or install directly via Cargo:
cargo install --path .

# Run a Vyom program
./target/release/vyom run examples/hello.vyom
# or directly:
./target/release/vyom examples/pattern_matching.vyom

# Start the interactive REPL
./target/release/vyom repl

# Start the LSP server
./target/release/vyom lsp

# Run all tests (including all 14 examples & LSP tests)
cargo test
```

## Quick Language Tour

```vyom
// Variables & constants
var count: int = 0;
const PI = 3.14159;

// Functions & closures
fn makeCounter() {
    var c = 0;
    fn inc() {
        c = c + 1;
        give c;
    }
    give inc;
}

// Classes, interfaces, inheritance, visibility, static members
interface Describable {
    fn describe(): string;
}

abstract class Shape implements Describable {
    static var total = 0;
    abstract fn area(): number;
    fn describe(): string {
        give "Area: " + this.area();
    }
}

class Rect extends Shape {
    fn init(w: number, h: number) {
        this.w = w;
        this.h = h;
        Shape.total = Shape.total + 1;
    }
    fn area(): number {
        give this.w * this.h;
    }
}

var r = new Rect(3, 4);
show(r.describe());   // Area: 12
show(r is Describable); // true

// Pattern matching & guards
var label = match [1, 2] {
    case [a, b] when a < b: "ascending";
    case _: "other";
};
show(label);
```

## Project Structure

```text
vyom/
├── Cargo.toml             # Rust package manifest
├── src/
│   ├── lib.rs             # Library module exports
│   ├── main.rs            # CLI (run, repl, lsp, --version)
│   ├── lexer.rs           # Tokenizer
│   ├── ast.rs             # AST definitions
│   ├── parser.rs          # Recursive-descent parser
│   ├── type_checker.rs    # Static type checker
│   ├── compiler.rs        # Bytecode compiler + constant folding
│   ├── vm.rs              # Stack-based virtual machine & builtins
│   └── lsp.rs             # Built-in Language Server Protocol server
├── tests/
│   ├── language_tests.rs  # Core language, OOP, & examples test suite
│   └── lsp_tests.rs       # LSP integration & stdio framing tests
├── examples/              # 14 example .vyom programs
├── README.md
├── CHARTER.md
└── LSP.md
```

## Built-in Functions

- `show(...)` — Print values to stdout
- `toString(val)` — Convert value to string
- `len(col)` — Length of string/list/tuple/dict/set/array
- `typeOf(val)` — Runtime type or class name
- `assert(cond[, msg])` — Runtime assertion
- `readFile(path)` / `writeFile(path, content)` — File I/O
- `globMatch(pattern, path)` — Glob matching
- `matchPattern(a, b)` — Structural equality helper
- `regexMatch(pat, text)` / `regexSearch(pat, text)` / `regexFindAll(pat, text)` / `regexMatchDict(pat, text)` — Built-in regex engine (supports `.`, `\d`, `\w`, `\s`, `[...]`, `|`, `(...)`, `(?P<name>...)`)

For LSP setup in VS Code, Neovim, Vim, and Emacs, see [LSP.md](LSP.md).
