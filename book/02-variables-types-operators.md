# Chapter 2: Variables, Types, and Operators

## Variables and Constants

In Vyom, you store data in **variables** (`var` or `let`) or **constants** (`const`).

- **`var` / `let`**: Mutable. You can reassign them later.
- **`const`**: Immutable. Once assigned, trying to change it causes a compile-time error.

```vyom
var score = 10;
let name = "Aarav";
const MAX_SCORE = 100;

score = score + 5; // OK
// MAX_SCORE = 200; // Error: Attempt to assign to constant 'MAX_SCORE'
```

## Data Types

Vyom has the following built-in types:

| Type | Example | Description |
| :--- | :--- | :--- |
| `int` | `42`, `-7` | 64-bit signed integer |
| `float` | `3.14`, `-0.5` | 64-bit floating-point number |
| `number` | `42` or `3.14` | Either `int` or `float` |
| `string` | `"hello"` | UTF-8 text |
| `bool` | `true`, `false` | Boolean value |
| `list` | `[1, 2, 3]` | Ordered, mutable sequence |
| `tuple` | `(1, 2)` | Fixed-size ordered sequence |
| `dict` | `{"a": 1}` | Key-value map |
| `set` | `set{1, 2}` | Unique unordered collection |
| `array` | `array[5]` | Fixed-size array |
| `any` | anything | Opts out of strict type checks |

## Optional Type Annotations

You can let Vyom infer types automatically, or you can write explicit type annotations using `:`:

```vyom
var age: int = 20;
var gpa: float = 3.85;
var greeting: string = "Welcome";
var passed: bool = true;
```

### Union Types (`|`)
A variable can accept more than one type using `|`:

```vyom
var id: int | string = 101;
id = "STU-101"; // Valid!
```

**Why use types?** Type annotations catch bugs *before* your program runs (at compile time) and also enforce correctness at runtime.

## Operators

### Arithmetic Operators
- `+` (addition, or string concatenation)
- `-` (subtraction)
- `*` (multiplication)
- `/` (division — returns `float`)
- `%` (modulo / remainder)

```vyom
show(10 + 3);   // 13
show(10 / 4);   // 2.5
show(10 % 3);   // 1
show("Hi " + "there!"); // Hi there!
```

### Comparison & Logical Operators
- Comparison: `==`, `!=`, `<`, `<=`, `>`, `>=`
- Logical: `&&` (AND), `||` (OR), `!` (NOT)

Logical operators use **short-circuit evaluation**: in `a && b`, if `a` is `false`, `b` is not evaluated.

## Exercises
1. Declare a `const` for `PI = 3.14159` and a `var radius: number = 5;`. Compute and print the area of the circle.
2. Create a variable `result: int | string` and assign it an integer first, then a string.
