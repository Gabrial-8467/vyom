# Chapter 6: Object-Oriented Programming

Vyom supports full Object-Oriented Programming (OOP) with classes, constructors, inheritance, interfaces, abstract classes, static members, and visibility modifiers.

## Classes and Constructors (`init`)

A **class** is a blueprint for objects. Use `fn init(...)` as the constructor and `this` to refer to the current instance:

```vyom
class Student {
    var name: string;
    var age: int;

    fn init(name: string, age: int) {
        this.name = name;
        this.age = age;
    }

    fn greet() {
        show("Hi, I am " + this.name);
    }
}

var s = Student("Riya", 20);
s.greet(); // Hi, I am Riya
```

## Inheritance (`extends` and `super`)

A subclass can inherit fields and methods from a parent class using `extends`, and call the parent's constructor or methods with `super`:

```vyom
class Animal {
    var name: string;
    fn init(name: string) {
        this.name = name;
    }
    fn speak() {
        show(this.name + " makes a sound.");
    }
}

class Dog extends Animal {
    fn init(name: string) {
        super.init(name);
    }
    fn speak() {
        show(this.name + " barks!");
    }
}

var d = Dog("Buddy");
d.speak(); // Buddy barks!
```

## Interfaces and Abstract Classes

- **`interface`**: Defines a contract of methods a class must implement (`implements`).
- **`abstract class`**: A base class that cannot be instantiated directly and may contain `abstract fn` methods that subclasses must override.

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
```

## Visibility & Static Members

- **`public`**: Accessible everywhere (default).
- **`private`**: Accessible only inside the defining class.
- **`protected`**: Accessible inside the defining class and its subclasses.
- **`static`**: Belongs to the class itself (`Shape.total`), not to individual instances.

## Exercises
1. Create an `Account` class with a `private var balance: number` and `deposit` / `withdraw` methods that prevent negative balances.
2. Create an `interface Playable` with `fn play()` and implement it in two classes: `Song` and `Video`.
