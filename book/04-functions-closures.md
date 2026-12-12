# Chapter 4: Functions and Closures

## Defining Functions

Functions group reusable logic. Use `fn` to declare a function and `give` (or `return`) to return a value:

```vyom
fn add(a: number, b: number): number {
    give a + b;
}

show(add(4, 6)); // 10
```

If a function doesn't return anything, you can omit the return type.

## Recursion

A function can call itself. Always include a **base case** so it doesn't run forever:

```vyom
fn factorial(n: int): int {
    if n <= 1 {
        give 1;
    }
    give n * factorial(n - 1);
}

show(factorial(5)); // 120
```

## First-Class Functions & Lambdas

In Vyom, functions are **first-class values**—you can store them in variables, pass them as arguments, and return them from other functions.

```vyom
var square = fn(x: int): int {
    give x * x;
};

show(square(7)); // 49
```

## Lexical Closures

A **closure** is a function that remembers ("captures") variables from the scope where it was created, even after that outer function has finished running:

```vyom
fn makeCounter() {
    var count = 0;
    fn inc() {
        count = count + 1;
        give count;
    }
    give inc;
}

var c1 = makeCounter();
show(c1()); // 1
show(c1()); // 2

var c2 = makeCounter();
show(c2()); // 1 (separate state!)
```

### How It Works
When `makeCounter()` finishes, `count` isn't destroyed because `inc` still holds a reference to it. Each call to `makeCounter()` creates a fresh `count` variable.

## Exercises
1. Write a recursive function `fib(n: int): int` that returns the `n`-th Fibonacci number.
2. Write a function `makeMultiplier(factor: number)` that returns a closure multiplying its input by `factor`.
