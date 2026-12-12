# Chapter 5: Pattern Matching

Pattern matching lets you inspect the shape and value of data cleanly, replacing long chains of `if / else if`.

## Basic `match` / `case`

```vyom
var code = 404;

match code {
    case 200:
        show("OK");
    case 404:
        show("Not Found");
    case 500:
        show("Server Error");
    case _:
        show("Unknown status");
}
```

`case _` is the **wildcard** pattern—it matches anything and acts as the default branch.

## OR Patterns (`|`)

Match multiple values in a single `case`:

```vyom
match day {
    case "Sat" | "Sun":
        show("Weekend!");
    case _:
        show("Weekday");
}
```

## Guards (`when`)

Add extra boolean conditions to a `case` using `when`:

```vyom
match num {
    case x when x < 0:
        show("Negative");
    case 0:
        show("Zero");
    case x when x > 0:
        show("Positive");
}
```

## Destructuring Collections

You can unpack lists, tuples, and dicts directly inside a pattern:

```vyom
var coords = (10, 20);

match coords {
    case (0, 0):
        show("Origin");
    case (x, 0):
        show("On X-axis at " + x);
    case (x, y):
        show("Point at (" + x + ", " + y + ")");
}
```

## The `is` Operator

Use `expr is pattern` to check if a value matches a pattern or type as a boolean expression:

```vyom
var val: any = 42;
if val is int {
    show("It is an integer!");
}
```

## Exercises
1. Write a `match` statement that classifies a student's `grade` (`90..100` -> `"A"`, `80..89` -> `"B"`, etc.) using `when` guards.
2. Destructure a list `[first, second]` in a `match` statement and print their sum.
