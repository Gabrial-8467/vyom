# Chapter 7: Error Handling and Modules

## Error Handling (`try` / `catch` / `throw`)

Programs encounter unexpected situations (like dividing by zero or invalid input). Instead of crashing, you can **throw** an error and **catch** it:

```vyom
fn divide(a: number, b: number): number {
    if b == 0 {
        throw "Cannot divide by zero";
    }
    give a / b;
}

try {
    show(divide(10, 0));
} catch err {
    show("Error caught: " + err);
}
```

### Stack Unwinding
If `divide` throws an error, Vyom unwinds the call stack until it finds the nearest enclosing `try / catch` block.

## Modules (`import`)

As your programs grow, split them into multiple `.vyom` files and import them:

```vyom
// math_utils.vyom
fn square(x: number): number {
    give x * x;
}
```

```vyom
// main.vyom
import "math_utils.vyom";

show(square(5)); // 25
```

Vyom also guards against circular imports automatically.

## Projects and Package Management

Initialize a structured Vyom project:

```bash
vyom init my_project
cd my_project
```

This creates:
- `vyom.toml` — project manifest & dependencies
- `src/main.vyom` — entry point
- `tests/basic_test.vyom` — starter test file

Manage dependencies with:
- `vyom add <source> [--as <name>]`
- `vyom remove <name>`
- `vyom list`

## Exercises
1. Write a function `parseAge(n: int)` that throws an error if `n < 0` or `n > 150`, and handle it with `try / catch`.
2. Create a `utils.vyom` file with two helper functions and import it into `main.vyom`.
