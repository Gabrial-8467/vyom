use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use vyom::compiler::{Compiler, Op};
use vyom::lexer::{Lexer, TokenType};
use vyom::parser::Parser;
use vyom::type_checker::TypeChecker;
use vyom::vm::{Value, VM};

fn eval(src: &str) -> Result<Value, String> {
    let tokens = Lexer::new(src).lex()?;
    let ast = Parser::new(tokens).parse()?;
    TypeChecker::new().check(&ast)?;
    let code = Compiler::compile_module(&ast, "<test>")?;
    let mut vm = VM::new();
    vm.run_code(&code)
}

fn vyom_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join("release")
        .join(if cfg!(windows) { "vyom.exe" } else { "vyom" })
}

#[test]
fn test_lexer_tokens_and_comments() {
    let toks = Lexer::new("const x = 42; show \"hi\"; // comment\n/* block */")
        .lex()
        .unwrap();
    let tys: Vec<TokenType> = toks
        .into_iter()
        .map(|t| t.ty)
        .filter(|t| *t != TokenType::Eof)
        .collect();
    assert_eq!(tys[0], TokenType::Const);
    assert_eq!(tys[1], TokenType::Ident);
    assert_eq!(tys[2], TokenType::Eq);
    assert!(tys.contains(&TokenType::Number));
    assert!(tys.contains(&TokenType::Say));
    assert!(tys.contains(&TokenType::String));

    assert!(Lexer::new("/* unterminated").lex().is_err());
    assert!(Lexer::new("\"unterminated").lex().is_err());
}

#[test]
fn test_constant_folding() {
    let tokens = Lexer::new("var x = 2 + 3 * 4;").lex().unwrap();
    let ast = Parser::new(tokens).parse().unwrap();
    let code = Compiler::compile_module(&ast, "<fold>").unwrap();
    assert!(!code.instructions.iter().any(|op| matches!(op, Op::Add | Op::Mul)));
}

#[test]
fn test_arithmetic_logic_and_short_circuit() {
    eval(
        r#"
        assert(1 + 2 * 3 == 7);
        assert((10 - 3) == 7);
        assert(10 % 3 == 1);
        assert(!false && true);
        assert(false || true);

        var side = 0;
        fn bump() { side = side + 1; give true; }
        assert((false && bump()) == false);
        assert(side == 0);
        assert((true || bump()) == true);
        assert(side == 0);
        "#,
    )
    .unwrap();
}

#[test]
fn test_control_flow_and_for_loop_int_inference() {
    eval(
        r#"
        var sum = 0;
        for i = 10 to 2 step -2 {
            sum = sum + i;
        }
        assert(sum == 30);

        var w = 0;
        while (w < 4) {
            w = w + 1;
        }
        assert(w == 4);

        var lp = 0;
        loop {
            when (lp == 3) { break; }
            lp = lp + 1;
        }
        assert(lp == 3);
        "#,
    )
    .unwrap();
}

#[test]
fn test_const_and_nested_const_enforcement() {
    assert!(eval("const x = 1; x = 2;").unwrap_err().contains("constant"));
    assert!(eval("fn outer() { const k = 10; fn inner() { k = 20; } inner(); } outer();")
        .unwrap_err()
        .contains("constant"));
    // Shadowing an outer const with a mutable inner var is allowed
    eval("fn outer() { const k = 10; fn inner() { var k = 1; k = 2; give k; } give inner(); } assert(outer() == 2);").unwrap();
}

#[test]
fn test_closures_and_loop_catch_match_captures() {
    eval(
        r#"
        fn makeCounter() {
            var c = 0;
            fn inc() { c = c + 1; give c; }
            give inc;
        }
        var cnt = makeCounter();
        assert(cnt() == 1);
        assert(cnt() == 2);

        fn test_captures() {
            var fns = [];
            for i = 1 to 2 {
                fns = [fn() { give i; }];
            }
            assert(fns[0]() == 2);

            var catch_fn: any = null;
            try { throw "boom"; } catch (err) { catch_fn = fn() { give err; }; }
            assert(catch_fn() == "boom");

            var match_fn = match [7, 8] {
                case [x, y]: fn() { give x + y; };
                case _: fn() { give 0; };
            };
            assert(match_fn() == 15);
        }
        test_captures();
        "#,
    )
    .unwrap();
}

#[test]
fn test_collections_and_subscripts() {
    eval(
        r#"
        var lst = [10, 20, 30];
        lst[1] = 99;
        assert(lst[1] == 99);
        assert(len(lst) == 3);

        var tup = (1, 2, 3);
        assert(tup[2] == 3);

        var d = {name: "Alice", age: 25};
        assert(d.name == "Alice");
        assert(d["age"] == 25);
        d.city = "NYC";
        assert(d["city"] == "NYC");

        var arr = array[3];
        arr[0] = 42;
        assert(arr[0] == 42);
        "#,
    )
    .unwrap();
}

#[test]
fn test_type_annotations_static_and_runtime() {
    eval(
        r#"
        const n: int = 5;
        var s: string = "vyom";
        fn add(a: int, b: int): int { give a + b; }
        assert(add(n, 7) == 12);
        assert(typeOf(s) == "string");
        "#,
    )
    .unwrap();

    assert!(eval("var x: int = 'bad';").is_err());
    assert!(eval("fn bad(): int { give 'x'; }").is_err());
}

#[test]
fn test_pattern_matching_guards_and_is_operator() {
    eval(
        r#"
        fn classify(v) {
            give match v {
                case 0 | 1: "small";
                case [a, b]: "pair:" + a + "," + b;
                case {role: "admin", name: n}: "admin:" + n;
                case [pt] when pt is {x: x, y: y}: "pt:" + x + "," + y;
                case int: "int";
                case _: "other";
            };
        }
        assert(classify(1) == "small");
        assert(classify([3, 4]) == "pair:3,4");
        assert(classify({role: "admin", name: "Ava"}) == "admin:Ava");
        assert(classify([{x: 3, y: 4}]) == "pt:3,4");
        assert(classify(42) == "int");
        assert(([10, 20] is [a, b]) == true);
        assert(a + b == 30);
        "#,
    )
    .unwrap();
}

#[test]
fn test_error_handling_across_functions() {
    eval(
        r#"
        fn safeDiv(a, b) {
            when (b == 0) { throw "division by zero"; }
            give a / b;
        }
        var msg = "";
        try {
            safeDiv(10, 0);
        } catch (err) {
            msg = err;
        }
        assert(msg == "division by zero");
        "#,
    )
    .unwrap();
}

#[test]
fn test_regex_and_glob_builtins() {
    eval(
        r#"
        assert(globMatch("**/*.rs", "src/vm.rs"));
        assert(!globMatch("*.py", "src/vm.rs"));
        assert(matchPattern([1, 2], [1, 2]));
        assert(regexSearch("cat|dog", "a dog ran") == "dog");
        var m = regexMatchDict("(?P<kind>item)-(\\d+)", "item-99");
        assert(m["kind"] == "item");
        assert(m["2"] == "99");
        "#,
    )
    .unwrap();
}

#[test]
fn test_all_14_examples_via_cli_binary() {
    let bin = vyom_bin();
    if !bin.exists() {
        // Fallback: run cargo build --release if binary wasn't built yet
        let status = Command::new("cargo")
            .args(["build", "--release"])
            .status()
            .expect("cargo build");
        assert!(status.success());
    }
    let examples_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("examples");
    let mut count = 0;
    for entry in fs::read_dir(&examples_dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().and_then(|s| s.to_str()) == Some("vyom") {
            let out = Command::new(&bin)
                .args(["run", path.to_str().unwrap()])
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "Example {:?} failed: {}",
                path,
                String::from_utf8_lossy(&out.stderr)
            );
            assert!(String::from_utf8_lossy(&out.stdout).contains("[Rust VM] Completed."));
            count += 1;
        }
    }
    assert_eq!(count, 14);
}

#[test]
fn test_cli_version_stdin_and_repl() {
    let bin = vyom_bin();
    let ver = Command::new(&bin).arg("--version").output().unwrap();
    assert!(ver.status.success());
    assert_eq!(String::from_utf8_lossy(&ver.stdout).trim(), "1.0.0");

    let mut child = Command::new(&bin)
        .arg("repl")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .as_mut()
        .unwrap()
        .write_all(b"var x = 10;\nshow(x + 5);\nquit\n")
        .unwrap();
    let repl_out = child.wait_with_output().unwrap();
    assert!(repl_out.status.success());
    assert!(String::from_utf8_lossy(&repl_out.stdout).contains("15"));
}

#[test]
fn test_oop_classes_methods_inheritance_and_super() {
    eval(
        r#"
        class Animal {
            fn init(name: string) {
                this.name = name;
            }
            fn speak(): string {
                give this.name + " makes a sound";
            }
        }

        class Dog extends Animal {
            fn init(name: string, breed: string) {
                super.init(name);
                this.breed = breed;
            }
            fn speak(): string {
                give super.speak() + " (woof!)";
            }
            fn info(): string {
                give this.name + " [" + this.breed + "]";
            }
            fn makeGreeter() {
                give fn(prefix) {
                    give prefix + " " + this.name;
                };
            }
        }

        var d1 = new Dog("Rex", "Labrador");
        var d2 = Dog("Buddy", "Beagle");

        assert(d1.name == "Rex");
        assert(d1.breed == "Labrador");
        assert(d1.info() == "Rex [Labrador]");
        assert(d1.speak() == "Rex makes a sound (woof!)");
        assert(d2.speak() == "Buddy makes a sound (woof!)");
        assert(typeOf(d1) == "Dog");
        assert(d1 is Dog);
        assert(d1 is Animal);

        var greeter = d1.makeGreeter();
        assert(greeter("Hello") == "Hello Rex");

        d1.age = 4;
        assert(d1.age == 4);
        "#,
    )
    .unwrap();
}

#[test]
fn test_oop_static_visibility_interfaces_and_abstract_classes() {
    eval(
        r#"
        interface Describable {
            fn describe(): string;
        }

        abstract class Shape implements Describable {
            static var count = 0;
            static const KIND = "Geometry";

            static fn total(): int {
                give Shape.count;
            }

            abstract fn area(): number;

            protected fn tag(): string {
                give "Shape";
            }

            fn describe(): string {
                give this.tag() + " area=" + this.area();
            }
        }

        class Rect extends Shape {
            fn init(w: number, h: number) {
                this.w = w;
                this.h = h;
                Shape.count = Shape.count + 1;
            }
            private fn secret(): int {
                give 99;
            }
            fn exposeSecret(): int {
                give this.secret();
            }
            fn area(): number {
                give this.w * this.h;
            }
            fn label(): string {
                give this.tag() + ":Rect";
            }
        }

        var r = new Rect(3, 4);
        assert(r.area() == 12);
        assert(r.describe() == "Shape area=12");
        assert(r.label() == "Shape:Rect");
        assert(r.exposeSecret() == 99);
        assert(Shape.total() == 1);
        assert(Shape.KIND == "Geometry");
        assert(r is Describable);
        assert(r is Shape);
        assert(r is Rect);
        "#,
    )
    .unwrap();

    // Private method cannot be called from outside
    assert!(eval(
        r#"
        class Box {
            private fn hidden() { give 1; }
        }
        var b = new Box();
        b.hidden();
        "#,
    )
    .unwrap_err()
    .contains("private"));

    // Protected method cannot be called from outside
    assert!(eval(
        r#"
        class Base {
            protected fn prot() { give 1; }
        }
        var b = new Base();
        b.prot();
        "#,
    )
    .unwrap_err()
    .contains("protected"));

    // Abstract class cannot be instantiated
    assert!(eval(
        r#"
        abstract class Abs {
            abstract fn m();
        }
        new Abs();
        "#,
    )
    .unwrap_err()
    .contains("abstract"));

    // Concrete class missing abstract method fails static check
    assert!(eval(
        r#"
        abstract class Abs {
            abstract fn m();
        }
        class Bad extends Abs {}
        "#,
    )
    .unwrap_err()
    .contains("abstract"));

    // Class missing interface method fails static check
    assert!(eval(
        r#"
        interface Runner {
            fn run();
        }
        class Broken implements Runner {}
        "#,
    )
    .unwrap_err()
    .contains("interface"));

    // Static const cannot be reassigned
    assert!(eval(
        r#"
        class Cfg {
            static const VER = 1;
        }
        Cfg.VER = 2;
        "#,
    )
    .unwrap_err()
    .contains("constant"));
}

#[test]
fn test_correctness_scoping_mutual_recursion_and_bounds() {
    eval(
        r#"
        // 1. Mutual recursion with type annotations
        fn is_even(n: int): bool {
            when (n == 0) { give true; }
            give is_odd(n - 1);
        }
        fn is_odd(n: int): bool {
            when (n == 0) { give false; }
            give is_even(n - 1);
        }
        assert(is_even(6) == true);
        assert(is_odd(5) == true);

        // 2. Block-scoped variable & const shadowing inside function
        fn scope_test(): int {
            var x = 10;
            {
                const x = 99;
                assert(x == 99);
            }
            // Outer x must still be mutable and equal to 10
            x = x + 5;
            give x;
        }
        assert(scope_test() == 15);

        // 3. Modulo by zero & out-of-bounds caught cleanly without VM panic
        var mod_err = "";
        try {
            var a = 5 % 0;
        } catch (e) {
            mod_err = e;
        }
        assert(mod_err == "modulo by zero");

        var idx_err = "";
        try {
            var lst = [1, 2];
            var v = lst[-1];
        } catch (e) {
            idx_err = e;
        }
        assert(idx_err != "");

        var set_err = "";
        try {
            var lst = [1, 2];
            lst[5] = 10;
        } catch (e) {
            set_err = e;
        }
        assert(set_err != "");
        "#,
    )
    .unwrap();
}

#[test]
fn test_stdlib_functions_and_inc_local_loop() {
    eval(
        r#"
        // Math
        assert(abs(-42) == 42);
        assert(min(10, 3, 7) == 3);
        assert(max(10, 3, 7) == 10);
        assert(pow(2, 5) == 32);
        assert(sqrt(16) == 4.0);
        assert(floor(3.9) == 3);
        assert(ceil(3.1) == 4);

        // Strings & Lists & Dicts
        var parts = split("a,b,c", ",");
        assert(len(parts) == 3);
        assert(join(parts, "-") == "a-b-c");
        assert(trim("  vyom  ") == "vyom");

        var nums = range(1, 5);
        assert(len(nums) == 4);
        push(nums, 99);
        assert(pop(nums) == 99);

        var d = {k1: 1, k2: 2};
        assert(len(keys(d)) == 2);
        assert(len(values(d)) == 2);

        // IncLocal fast loop
        var i = 0;
        while (i < 1000) {
            i = i + 1;
        }
        assert(i == 1000);
        "#,
    )
    .unwrap();
}

#[test]
fn test_module_imports_and_cycle_guard() {
    let tmp = std::env::temp_dir().join("vyom_import_test");
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).unwrap();

    let lib_path = tmp.join("math_lib.vyom");
    fs::write(
        &lib_path,
        r#"
        fn square(x: int): int {
            give x * x;
        }
        const LIB_VER = 42;
        "#,
    )
    .unwrap();

    let main_path = tmp.join("main.vyom");
    fs::write(
        &main_path,
        r#"
        import "math_lib.vyom";
        import "math_lib.vyom";
        assert(square(7) == 49);
        assert(LIB_VER == 42);
        "#,
    )
    .unwrap();

    let bin = vyom_bin();
    let out = Command::new(&bin)
        .args(["run", main_path.to_str().unwrap()])
        .output()
        .unwrap();
    let _ = fs::remove_dir_all(&tmp);

    assert!(
        out.status.success(),
        "Import test failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn test_json_and_formatter_cli() {
    eval(
        r#"
        var obj = jsonParse("{\"name\":\"Vyom\",\"ver\":1,\"tags\":[\"rust\",\"fast\"],\"ok\":true}");
        assert(obj["name"] == "Vyom");
        assert(obj["ver"] == 1);
        assert(obj["tags"][0] == "rust");
        assert(obj["ok"] == true);

        var out = jsonStringify({a: 1, b: [true, "hi"]});
        var back = jsonParse(out);
        assert(back["a"] == 1);
        assert(back["b"][1] == "hi");
        "#,
    )
    .unwrap();

    let formatted = vyom::fmt::format_source("fn add(a, b) {\n   give a + b;\n}\n");
    assert_eq!(formatted, "fn add(a, b) {\n    give a + b;\n}\n");
}

#[test]
fn test_time_env_conversions_and_debug_cli_commands() {
    eval(
        r#"
        assert(toInt("42") == 42);
        assert(toInt(3.9) == 3);
        assert(toFloat("3.5") == 3.5);
        assert(toFloat(7) == 7.0);
        assert(time() > 0.0);
        sleep(1);
        assert(env("PATH") != null);
        assert(env("__VYOM_NONEXISTENT_ENV__") == null);
        "#,
    )
    .unwrap();

    let bin = vyom_bin();
    let sample = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("examples")
        .join("hello.vyom");
    for subcmd in ["tokens", "ast", "bytecode"] {
        let out = Command::new(&bin)
            .args([subcmd, sample.to_str().unwrap()])
            .output()
            .unwrap();
        assert!(out.status.success(), "vyom {} failed", subcmd);
        assert!(!out.stdout.is_empty());
    }
}

#[test]
fn test_private_protected_const_instance_fields_and_stack_trace() {
    eval(
        r#"
        class Account {
            private var balance = 0;
            protected var owner = "Anon";
            const id = 101;

            fn init(owner: string, initial: int) {
                this.owner = owner;
                this.balance = initial;
            }
            fn deposit(amt: int) {
                this.balance = this.balance + amt;
            }
            fn getBalance(): int {
                give this.balance;
            }
        }

        class Savings extends Account {
            fn getOwner(): string {
                give this.owner;
            }
        }

        var s = new Savings("Alice", 500);
        s.deposit(250);
        assert(s.getBalance() == 750);
        assert(s.getOwner() == "Alice");
        assert(s.id == 101);
        "#,
    )
    .unwrap();

    // Private instance field cannot be read from outside
    assert!(eval(
        r#"
        class Secret { private var pin = 1234; }
        var x = new Secret();
        show(x.pin);
        "#,
    )
    .unwrap_err()
    .contains("private"));

    // Protected instance field cannot be written from outside
    assert!(eval(
        r#"
        class Base { protected var tag = "a"; }
        var b = new Base();
        b.tag = "b";
        "#,
    )
    .unwrap_err()
    .contains("protected"));

    // Stack trace on uncaught error via CLI
    let tmp = std::env::temp_dir().join("vyom_trace_test.vyom");
    fs::write(
        &tmp,
        r#"
        fn inner() { throw "boom"; }
        fn outer() { inner(); }
        outer();
        "#,
    )
    .unwrap();
    let out = Command::new(vyom_bin())
        .args(["run", tmp.to_str().unwrap()])
        .output()
        .unwrap();
    let _ = fs::remove_file(&tmp);
    assert!(!out.status.success());
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("Stack trace:") && err.contains("outer") && err.contains("inner"));
}

#[test]
fn test_cross_file_import_type_checking() {
    let tmp = std::env::temp_dir().join("vyom_tc_import");
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).unwrap();

    fs::write(
        tmp.join("lib.vyom"),
        "fn typed_add(a: int, b: int): int { give a + b; }\n",
    )
    .unwrap();

    let mut tc = TypeChecker::new();
    tc.base_dir = tmp.clone();

    let ok_stmts = Parser::new(Lexer::new("import \"lib.vyom\";\nvar z: int = typed_add(1, 2);").lex().unwrap())
        .parse()
        .unwrap();
    assert!(tc.check(&ok_stmts).is_ok());

    let mut tc2 = TypeChecker::new();
    tc2.base_dir = tmp.clone();
    let bad_stmts = Parser::new(Lexer::new("import \"lib.vyom\";\nvar z: int = typed_add('x', 2);").lex().unwrap())
        .parse()
        .unwrap();
    let err = tc2.check(&bad_stmts).unwrap_err();
    let _ = fs::remove_dir_all(&tmp);
    assert!(err.contains("Argument type mismatch"));
}

#[test]
fn test_ide_state_editing_diagnostics_format_and_run() {
    use std::time::{SystemTime, UNIX_EPOCH};
    use vyom::ide::IdeState;

    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let tmp_path = std::env::temp_dir().join(format!("vyom_ide_test_{nanos}.vyom"));
    std::fs::write(&tmp_path, "fn main() {\n    print(\"ok\");\n}\n").unwrap();

    let mut state = IdeState::new(Some(tmp_path.to_str().unwrap()));
    assert!(state.diagnostic.is_none(), "valid file should have no diagnostic");
    assert!(!state.dirty);

    // Edit: insert a line with `{` and verify auto-indent on newline
    state.cursor_row = 1;
    state.cursor_col = state.lines[1].chars().count();
    state.insert_newline();
    for ch in "when (true) {".chars() {
        state.insert_char(ch);
    }
    state.insert_newline();
    assert!(
        state.lines[state.cursor_row].starts_with("        "),
        "expected 8-space auto-indent after `when (true) {{`, got {:?}",
        state.lines[state.cursor_row]
    );

    // Close the block and verify formatting + diagnostics
    for ch in "}".chars() {
        state.insert_char(ch);
    }
    state.format();
    assert!(
        state.diagnostic.is_none(),
        "formatted valid code should have no diagnostic: {:?}",
        state.diagnostic
    );

    // Introduce a type error and verify live diagnostic catches it
    state.lines.insert(1, "let bad: int = \"oops\";".to_string());
    state.refresh_diagnostics();
    assert!(state.diagnostic.is_some(), "expected diagnostic for type mismatch");

    // Remove the bad line, save, and clean up
    state.lines.remove(1);
    state.save();
    assert!(!state.dirty);
    let saved = std::fs::read_to_string(&tmp_path).unwrap();
    assert!(saved.contains("when (true)"));
    let _ = std::fs::remove_file(&tmp_path);
}

#[test]
fn test_mandatory_semicolon_enforcement() {
    for src in [
        "let x = 1",
        "fn main() { show(1) }",
        "fn f() { return 1 }",
        "import \"foo.vyom\"",
    ] {
        let tokens = vyom::lexer::Lexer::new(src).lex().unwrap();
        let res = vyom::parser::Parser::new(tokens).parse();
        assert!(res.is_err(), "expected missing ';' error for: {src}");
    }
    let multi = "let a = 1\nlet b = 2;";
    let tokens = vyom::lexer::Lexer::new(multi).lex().unwrap();
    let err = vyom::parser::Parser::new(tokens).parse().unwrap_err();
    assert!(err.contains("line 1"), "expected error on line 1, got: {err}");
}

#[test]
fn test_vyom_init_run_and_test_cli() {
    use std::process::Command;
    use std::time::{SystemTime, UNIX_EPOCH};

    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let proj_dir = std::env::temp_dir().join(format!("vyom_proj_{nanos}"));
    let bin = env!("CARGO_BIN_EXE_vyom");

    let init_out = Command::new(bin)
        .args(["init", proj_dir.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(init_out.status.success(), "init failed: {:?}", init_out);
    assert!(proj_dir.join("vyom.toml").is_file());
    assert!(proj_dir.join("src/main.vyom").is_file());
    assert!(proj_dir.join("tests/basic_test.vyom").is_file());

    let run_out = Command::new(bin)
        .arg("run")
        .current_dir(&proj_dir)
        .output()
        .unwrap();
    assert!(run_out.status.success(), "run failed: {:?}", run_out);
    let stdout = String::from_utf8_lossy(&run_out.stdout);
    assert!(stdout.contains("Hello from"), "unexpected stdout: {stdout}");

    let test_out = Command::new(bin)
        .arg("test")
        .current_dir(&proj_dir)
        .output()
        .unwrap();
    assert!(test_out.status.success(), "test failed: {:?}", test_out);
    let t_stdout = String::from_utf8_lossy(&test_out.stdout);
    assert!(t_stdout.contains("1 passed, 0 failed"), "unexpected test output: {t_stdout}");

    let _ = std::fs::remove_dir_all(&proj_dir);
}
