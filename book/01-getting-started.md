# Chapter 1: Getting Started

## What is Vyom?

**Vyom** is a modern programming language written **100% in Rust** with zero external dependencies. It is designed to be:
- **Clean and readable** like Python or JavaScript.
- **Structured** with full Object-Oriented Programming (classes, interfaces, abstract classes, visibility modifiers).
- **Expressive** with Rust-style pattern matching (`match`, `case`, `when` guards, destructuring).
- **Safe** with optional type annotations checked both before running (statically) and while running (at runtime).

## Installing Vyom

If you have Rust installed (`rustc` and `cargo`), you can build and install Vyom from source:

```bash
git clone https://github.com/Gabrial-8467/vyom.git
cd vyom
cargo build --release
cargo install --path .
```

Verify the installation:

```bash
vyom --version
```

## Your First Program

Create a file named `hello.vyom`:

```vyom
// This is a single-line comment
show("Hello, Vyom!");
```

Run it from your terminal:

```bash
vyom run hello.vyom
```

### Key Rules to Remember
1. **Statements end with a semicolon (`;`)** — just like C, Java, or Rust.
2. **Comments**: Use `//` for single-line comments and `/* ... */` for multi-line block comments.
3. **`show(...)`** is the built-in function to print values to the screen.

## Using the Interactive REPL

If you want to experiment quickly without creating a file, start the **REPL** (Read-Eval-Print Loop):

```bash
vyom repl
```

You can type expressions and statements directly and see results immediately.

## Exercises
1. Create a file `intro.vyom` that prints your name, your major, and your favorite programming language on three separate lines.
2. Start `vyom repl` and test basic math like `2 + 3 * 4;`.
