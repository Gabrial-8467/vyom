# Chapter 3: Control Flow and Collections

## Conditional Statements (`if` / `else`)

```vyom
var marks = 85;

if marks >= 90 {
    show("Grade: A");
} else if marks >= 75 {
    show("Grade: B");
} else {
    show("Grade: C");
}
```

## Loops

### 1. `while` Loop
Repeats as long as the condition is `true`:

```vyom
var i = 1;
while i <= 5 {
    show(i);
    i = i + 1;
}
```

### 2. `for` Range Loop
Iterates over a numeric range `start..end` (exclusive of `end`):

```vyom
for i in 0..5 {
    show(i); // prints 0, 1, 2, 3, 4
}
```

### 3. `loop` and `break`
An infinite loop that stops when `break` is executed:

```vyom
var count = 0;
loop {
    if count == 3 {
        break;
    }
    show(count);
    count = count + 1;
}
```

## Collections

### Lists (`[...]`)
Ordered, mutable, and zero-indexed:

```vyom
var nums = [10, 20, 30];
show(nums[0]); // 10
nums[1] = 25;
```

### Tuples (`(...)`)
Fixed-size ordered values—great for returning multiple values or representing pairs:

```vyom
var point = (3, 4);
show(point[0]); // 3
```

### Dictionaries (`{key: value}`)
Store key-value pairs for fast lookup:

```vyom
var student = {"name": "Maya", "year": 2};
show(student["name"]); // Maya
student["year"] = 3;
```

### Sets (`set{...}`)
Store unique values:

```vyom
var tags = set{"rust", "vyom", "rust"};
```

### Fixed Arrays (`array[size]`)
Pre-allocated array of a fixed size:

```vyom
var buf = array[4];
buf[0] = 99;
```

## Exercises
1. Write a `for` loop that prints only the even numbers from `0` to `20`.
2. Create a `dict` representing a book (`title`, `author`, `pages`) and print each field.
