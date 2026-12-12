# Vyom Language Documentation

Vyom is a fast, expressive programming language written **100% in Rust** with zero external crate dependencies. It combines clean syntax, full object-oriented programming, advanced pattern matching, optional static/runtime typing, and built-in developer tooling.

---

## Table of Contents

1. [Installation & CLI](#installation--cli)
2. [Variables & Constants](#variables--constants)
3. [Data Types & Type Annotations](#data-types--type-annotations)
4. [Operators & Control Flow](#operators--control-flow)
5. [Collections](#collections)
6. [Functions & Closures](#functions--closures)
7. [Pattern Matching](#pattern-matching)
8. [Object-Oriented Programming (OOP)](#object-oriented-programming-oop)
9. [Error Handling](#error-handling)
10. [Modules & Package Management](#modules--package-management)
11. [Built-in Tooling](#built-in-tooling)

---

## Installation & CLI

### Building from Source

```bash
git clone https://github.com/Gabrial-8467/vyom.git
cd vyom
cargo build --release
cargo install --path .
```

### CLI Commands

| Command | Description |
| :--- | :--- |
| `vyom run <file.vyom>` (or `vyom <file.vyom>`) | Compile and execute a Vyom file |
| `vyom repl` | Start the interactive REPL |
| `vyom lsp` | Start the Language Server Protocol (LSP) server |
| `vyom ide [file.vyom]` | Launch the built-in terminal IDE |
| `vyom fmt <file.vyom>` | Format Vyom source code |
| `vyom init [name]` | Initialize a new Vyom project (`vyom.toml`, `src/main.vyom`, `tests/basic_test.vyom`) |
| `vyom test` | Run all `.vyom` tests in `tests/` |
| `vyom add <source> [--as <name>]` | Add a package dependency |
| `vyom remove <name>` | Remove a package dependency |
| `vyom list` | List installed dependencies |
| `vyom --version` | Print the Vyom version |

---

## Variables & Constants

Use `var` or `let` for mutable variables, and `const` for immutable constants. Statements end with `;`.

```vyom
var count = 0;
let name: string = "Vyom";
const PI = 3.14159;

count = count + 1;
```

---

## Data Types & Type Annotations

Vyom supports optional type annotations checked both statically and at runtime:

- **Primitives**: `int`, `float`, `number` (`int` or `float`), `string`, `bool`, `any`
- **Collections**: `list`, `tuple`, `dict`, `set`, `array`
- **Union Types**: Combine types with `|` (e.g., `int | string`)

```vyom
var age: int = 21;
var price: float = 19.99;
var id: int | string = "usr_123";
```

---

## Operators & Control Flow

### Operators
- **Arithmetic**: `+`, `-`, `*`, `/`, `%`
- **Comparison**: `==`, `!=`, `<`, `<=`, `>`, `>=`
- **Logical**: `&&`, `||`, `!` (with short-circuit evaluation)
- **Pattern check**: `expr is pattern`

### Control Flow

```vyom
// if / else
if age >= 18 {
    show("Adult");
} else {
    show("Minor");
}

// while loop
var i = 0;
while i < 5 {
    show(i);
    i = i + 1;
}

// for range loop
for n in 0..5 {
    show(n);
}

// infinite loop with break
loop {
    if done {
        break;
    }
}
```

---

## Collections

```vyom
var items = [1, 2, 3];                // List
var pair = (10, 20);                  // Tuple
var user = {"name": "Ada", "id": 1};  // Dict
var tags = set{"a", "b"};             // Set
var fixed = array[5];                 // Fixed-size Array
```

---

## Functions & Closures

Functions are declared with `fn` and return values using `give` (or `return`). Functions are first-class values and support lexical closures.

```vyom
fn add(a: number, b: number): number {
    give a + b;
}

fn makeCounter() {
    var c = 0;
    fn inc() {
        c = c + 1;
        give c;
    }
    give inc;
}

var counter = makeCounter();
show(counter()); // 1
show(counter()); // 2
```

Anonymous function expressions:

```vyom
var double = fn(x: int): int {
    give x * 2;
};
```

---

## Pattern Matching

Vyom supports `match` / `case` statements and expressions with `when` guards, `|` OR patterns, type patterns, and destructuring for lists, tuples, and dicts.

```vyom
match value {
    case 0:
        show("zero");
    case 1 | 2:
        show("one or two");
    case [head, ...tail] when head > 0:
        show("positive head: " + head);
    case _:
        show("other");
}

// `is` operator
if x is int {
    show("x is an integer");
}
```

---

## Object-Oriented Programming (OOP)

Vyom supports classes, single inheritance (`extends`), interfaces (`interface` / `implements`), abstract classes/methods (`abstract`), static members (`static`), and visibility modifiers (`public`, `private`, `protected`).

```vyom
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
    private var w: number;
    private var h: number;

    fn init(w: number, h: number) {
        this.w = w;
        this.h = h;
        Shape.total = Shape.total + 1;
    }

    fn area(): number {
        give this.w * this.h;
    }
}

var r = Rect(3, 4);
show(r.describe()); // Area: 12
```

---

## Error Handling

Use `try`, `catch`, and `throw` for exception handling across function calls:

```vyom
fn divide(a: number, b: number): number {
    if b == 0 {
        throw "Division by zero";
    }
    give a / b;
}

try {
    show(divide(10, 0));
} catch err {
    show("Caught error: " + err);
}
```

---

## Modules & Package Management

Import local `.vyom` files or installed packages from `vyom_modules/`:

```vyom
import "math_utils.vyom";
```

Initialize a project with `vyom init` to create a `vyom.toml` manifest, then manage dependencies with `vyom add`, `vyom remove`, and `vyom list`.

---

## Built-in Tooling

- **REPL**: Run `vyom repl` for interactive evaluation.
- **Formatter**: Run `vyom fmt <file.vyom>` for consistent 4-space indentation.
- **LSP & VS Code**: Run `vyom lsp` or install the `vscode-vyom` extension for syntax highlighting, diagnostics, hover info, and go-to-definition.
