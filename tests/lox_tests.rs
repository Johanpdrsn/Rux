use rux::interpreter::Interpreter;
use rux::vm::InterpretError;

fn run_lox(source: &str) -> Result<String, (InterpretError, String, String)> {
    run_lox_inner(source, false)
}

fn run_lox_stress_gc(source: &str) -> Result<String, (InterpretError, String, String)> {
    run_lox_inner(source, true)
}

fn run_lox_inner(source: &str, stress_gc: bool) -> Result<String, (InterpretError, String, String)> {
    let mut interp = Interpreter::new();
    interp.vm_mut().heap.stress_gc = stress_gc;
    let mut out = Vec::new();
    let mut err = Vec::new();
    match interp.interpret_with_io(source, &mut out, &mut err) {
        Ok(()) => Ok(String::from_utf8(out).unwrap()),
        Err(e) => Err((
            e,
            String::from_utf8(out).unwrap(),
            String::from_utf8(err).unwrap(),
        )),
    }
}

fn assert_output(source: &str, expected: &str) {
    let actual = run_lox(source).expect("Expected Lox program to succeed");
    assert_eq!(actual, expected);
    // Also verify identical output under stress GC.
    let actual_gc = run_lox_stress_gc(source).expect("Expected Lox program to succeed under GC");
    assert_eq!(actual_gc, expected);
}

fn assert_compile_error(source: &str, expected_substring: &str) {
    let (err, _, stderr) = run_lox(source).expect_err("Expected compile error");
    assert_eq!(err, InterpretError::CompileError, "stderr: {stderr}");
    assert!(
        stderr.contains(expected_substring),
        "Expected stderr to contain {:?}, got:\n{}",
        expected_substring,
        stderr
    );
}

fn assert_runtime_error(source: &str, expected_substring: &str) {
    let (err, _, stderr) = run_lox(source).expect_err("Expected runtime error");
    assert!(
        matches!(err, InterpretError::RuntimeError(_)),
        "Expected RuntimeError, got {:?}, stderr: {}",
        err,
        stderr
    );
    assert!(
        stderr.contains(expected_substring),
        "Expected stderr to contain {:?}, got:\n{}",
        expected_substring,
        stderr
    );
}

// =========================================================================
// Chapter 17–19: Expressions, Types, Comparisons, Strings
// =========================================================================

#[test]
fn arithmetic_and_precedence() {
    assert_output(
        r#"
        print 1 + 2 * 3;
        print (1 + 2) * 3;
        print 10 - 3 - 2;
        print 8 / 2 / 2;
        print -(-5);
        print 1.5 + 2.25;
        "#,
        "7\n9\n5\n2\n5\n3.75\n",
    );
}

#[test]
fn booleans_nil_and_truthiness() {
    assert_output(
        r#"
        print true;
        print false;
        print nil;
        print !true;
        print !false;
        print !nil;
        print !!0;
        print !!"";
        print !123;
        "#,
        "true\nfalse\nnil\nfalse\ntrue\ntrue\ntrue\ntrue\nfalse\n",
    );
}

#[test]
fn equality_and_comparisons() {
    assert_output(
        r#"
        print 1 == 1;
        print 1 == 2;
        print 1 != 2;
        print 1 == "1";
        print nil == nil;
        print nil == false;
        print 0 == false;
        print "abc" == "ab" + "c";
        print "abc" != "def";
        print 1 < 2;
        print 2 < 2;
        print 2 <= 2;
        print 3 <= 2;
        print 3 > 2;
        print 2 > 2;
        print 2 >= 2;
        print 1 >= 2;
        "#,
        "true\nfalse\ntrue\nfalse\ntrue\nfalse\nfalse\ntrue\ntrue\ntrue\nfalse\ntrue\nfalse\ntrue\nfalse\ntrue\nfalse\n",
    );
}

#[test]
fn string_concatenation_and_type_errors() {
    assert_output(
        r#"
        print "st" + "ri" + "ng";
        print "" + "hello";
        "#,
        "string\nhello\n",
    );

    assert_runtime_error("print 1 + \"a\";", "Operands must be two numbers or two strings.");
    assert_runtime_error("print \"a\" + 1;", "Operands must be two numbers or two strings.");
    assert_runtime_error("print -\"a\";", "Operand must be a number.");
    assert_runtime_error("print \"a\" - \"b\";", "Operands must be numbers.");
    assert_runtime_error("print true < false;", "Operands must be numbers.");
}

// =========================================================================
// Chapter 21–22: Global & Local Variables, Scoping
// =========================================================================

#[test]
fn global_variables() {
    assert_output(
        r#"
        var a;
        print a;
        var breakfast = "beignets";
        var beverage = "cafe au lait";
        breakfast = "beignets with " + beverage;
        print breakfast;
        var a = 1;
        var b = 2;
        print a = b = 42;
        print a;
        print b;
        "#,
        "nil\nbeignets with cafe au lait\n42\n42\n42\n",
    );

    assert_runtime_error("print nonexistent;", "Undefined variable 'nonexistent'.");
    assert_runtime_error("nonexistent = 1;", "Undefined variable 'nonexistent'.");
    assert_compile_error("var a = 1; var b = 2; a + b = 3;", "Invalid assignment target.");
}

#[test]
fn local_variables_and_shadowing() {
    assert_output(
        r#"
        var a = "global a";
        var b = "global b";
        var c = "global c";
        {
            var a = "outer a";
            var b = "outer b";
            {
                var a = "inner a";
                print a;
                print b;
                print c;
            }
            print a;
            print b;
            print c;
        }
        print a;
        print b;
        print c;
        "#,
        "inner a\nouter b\nglobal c\nouter a\nouter b\nglobal c\nglobal a\nglobal b\nglobal c\n",
    );

    assert_compile_error(
        "{ var a = 1; var a = 2; }",
        "Already a variable with this name in this scope.",
    );
    assert_compile_error(
        "var a = \"outer\"; { var a = a; }",
        "Can't read local variable in its own initializer.",
    );
}

// =========================================================================
// Chapter 23: Control Flow (if/else, and/or, while, for)
// =========================================================================

#[test]
fn if_else_and_logical_operators() {
    assert_output(
        r#"
        if (true) print "yes"; else print "no";
        if (false) print "yes"; else print "no";
        if (nil) print "truthy"; else print "falsey";
        if (0) print "zero truthy";

        // Dangling else binds to nearest if.
        if (true) if (false) print "a"; else print "b";

        // Short-circuiting & return values.
        print "hi" or 2;
        print nil or "yes";
        print false or nil;
        print "hi" and 2;
        print nil and "no";
        print false and "no";

        var sideEffect = false;
        fun trigger() { sideEffect = true; return true; }
        true or trigger();
        print sideEffect;
        false and trigger();
        print sideEffect;
        "#,
        "yes\nno\nfalsey\nzero truthy\nb\nhi\nyes\nnil\n2\nnil\nfalse\nfalse\nfalse\n",
    );

    assert_compile_error("if (true) var x = 1;", "Expect expression.");
}

#[test]
fn while_and_for_loops() {
    assert_output(
        r#"
        var i = 0;
        var sum = 0;
        while (i < 5) {
            sum = sum + i;
            i = i + 1;
        }
        print sum;

        var total = 0;
        for (var j = 1; j <= 5; j = j + 1) {
            total = total + j;
        }
        print total;

        // Loop with omitted initializer and increment.
        var k = 3;
        for (; k > 0;) {
            print k;
            k = k - 1;
        }
        "#,
        "10\n15\n3\n2\n1\n",
    );
}

// =========================================================================
// Chapter 24: Functions, Calls, Recursion, Native Functions, Stack Traces
// =========================================================================

#[test]
fn functions_recursion_and_natives() {
    assert_output(
        r#"
        fun fib(n) {
            if (n < 2) return n;
            return fib(n - 2) + fib(n - 1);
        }
        print fib(10);

        fun noReturn() {}
        print noReturn();

        fun earlyReturn(x) {
            if (x > 0) return "pos";
            return;
        }
        print earlyReturn(1);
        print earlyReturn(0);

        print fib;
        print clock;
        var t = clock();
        print t > 0;
        "#,
        "55\nnil\npos\nnil\n<fn fib>\n<native fn>\ntrue\n",
    );

    assert_compile_error("return 1;", "Can't return from top-level code.");
    assert_runtime_error("fun f(a, b) {} f(1);", "Expected 2 arguments but got 1.");
    assert_runtime_error("clock(1);", "Expected 0 arguments but got 1.");
    assert_runtime_error("123();", "Can only call functions and classes.");
}

#[test]
fn stack_trace_and_stack_overflow() {
    let (err, _, stderr) = run_lox(
        r#"
fun a() { b(); }
fun b() { c(); }
fun c() {
    var x = 1 + "oops";
}
a();
"#,
    )
    .expect_err("Expected runtime error");
    assert!(matches!(err, InterpretError::RuntimeError(_)));
    assert!(stderr.contains("Operands must be two numbers or two strings."));
    assert!(stderr.contains("[line 5] in c()"));
    assert!(stderr.contains("[line 3] in b()"));
    assert!(stderr.contains("[line 2] in a()"));
    assert!(stderr.contains("[line 7] in script"));

    assert_runtime_error("fun boom() { boom(); } boom();", "Stack overflow.");
}

// =========================================================================
// Chapter 25: Closures & Upvalues
// =========================================================================

#[test]
fn closures_open_closed_shared_and_nested() {
    assert_output(
        r#"
        fun makeCounter() {
            var count = 0;
            fun inc() {
                count = count + 1;
                return count;
            }
            return inc;
        }

        var c1 = makeCounter();
        var c2 = makeCounter();
        print c1();
        print c1();
        print c2();
        print c1();

        // Shared mutable upvalue between two closures.
        var get;
        var set;
        fun pair() {
            var x = "initial";
            fun g() { return x; }
            fun s(v) { x = v; }
            get = g;
            set = s;
        }
        pair();
        print get();
        set("updated");
        print get();

        // 3-level nested closure (upvalue-of-upvalue).
        fun outer() {
            var x = "deep";
            fun middle() {
                fun inner() {
                    print x;
                }
                return inner;
            }
            return middle();
        }
        outer()();

        // Block-scoped upvalue closed on scope exit.
        var f;
        {
            var a = "closed-on-block-exit";
            fun capture() { print a; }
            f = capture;
        }
        f();
        "#,
        "1\n2\n1\n3\ninitial\nupdated\ndeep\nclosed-on-block-exit\n",
    );
}

#[test]
fn closure_in_loop_and_siblings() {
    assert_output(
        r#"
        var f1;
        var f2;
        for (var i = 0; i < 2; i = i + 1) {
            fun capture() { print i; }
            if (i == 0) f1 = capture;
            else f2 = capture;
        }
        // In Lox, the loop variable is shared across iterations and closed at loop end (i == 2).
        f1();
        f2();
        "#,
        "2\n2\n",
    );
}

// =========================================================================
// Chapter 27–28: Classes, Instances, Methods, `this`, Initializers, Fields
// =========================================================================

#[test]
fn classes_instances_fields_and_methods() {
    assert_output(
        r#"
        class Scone {
            topping(first, second) {
                print "scone with " + first + " and " + second;
            }
        }

        print Scone;
        var scone = Scone();
        print scone;
        scone.topping("berries", "cream");

        // Dynamic fields.
        scone.price = 4.5;
        print scone.price;

        // Bound method extraction.
        var bound = scone.topping;
        bound("jam", "butter");

        // Field shadows method.
        fun custom(a, b) {
            print "field: " + a + " + " + b;
        }
        scone.topping = custom;
        scone.topping("x", "y");
        "#,
        "Scone\nScone instance\nscone with berries and cream\n4.5\nscone with jam and butter\nfield: x + y\n",
    );

    assert_runtime_error("var x = 1; print x.foo;", "Only instances have properties.");
    assert_runtime_error("var x = 1; x.foo = 2;", "Only instances have fields.");
    assert_runtime_error("var x = 1; x.foo();", "Only instances have methods.");
    assert_runtime_error(
        "class Foo {} var f = Foo(); print f.missing;",
        "Undefined property 'missing'.",
    );
    assert_runtime_error(
        "class Foo {} var f = Foo(); f.missing();",
        "Undefined property 'missing'.",
    );
}

#[test]
fn initializers_this_and_nested_closures_in_methods() {
    assert_output(
        r#"
        class CoffeeMaker {
            init(coffee) {
                this.coffee = coffee;
                if (coffee == "decaf") return;
                this.ready = true;
            }

            brew() {
                print "Enjoy your cup of " + this.coffee;
                this.coffee = nil;
            }

            makeCallback() {
                fun cb() {
                    print "callback: " + this.coffee;
                }
                return cb;
            }
        }

        var maker = CoffeeMaker("espresso");
        print maker.ready;
        var cb = maker.makeCallback();
        cb();
        maker.brew();

        // Direct call to init() returns this.
        var same = maker.init("decaf");
        print same == maker;
        print same.coffee;
        "#,
        "true\ncallback: espresso\nEnjoy your cup of espresso\ntrue\ndecaf\n",
    );

    assert_compile_error("print this;", "Can't use 'this' outside of a class.");
    assert_compile_error(
        "fun f() { print this; }",
        "Can't use 'this' outside of a class.",
    );
    assert_compile_error(
        "class Foo { init() { return 123; } }",
        "Can't return a value from an initializer.",
    );
    assert_runtime_error(
        "class Foo {} Foo(1);",
        "Expected 0 arguments but got 1.",
    );
    assert_runtime_error(
        "class Foo { init(a) {} } Foo();",
        "Expected 1 arguments but got 0.",
    );
}

// =========================================================================
// Chapter 29: Inheritance & `super`
// =========================================================================

#[test]
fn inheritance_and_super() {
    assert_output(
        r#"
        class Doughnut {
            cook() {
                print "Dunk in the fryer.";
            }
        }

        class Cruller < Doughnut {
            cook() {
                super.cook();
                print "Pipe full of creme patissiere.";
            }
        }

        Cruller().cook();

        // Multi-level super dispatch: B.test() must call A.method(), NOT B.method()!
        class A {
            method() {
                print "A method";
            }
        }

        class B < A {
            method() {
                print "B method";
            }

            test() {
                super.method();
                var m = super.method;
                m();
            }
        }

        class C < B {}

        C().test();

        // `super` captured inside a closure in a local class.
        fun localInheritance() {
            class Base {
                greet() { return "hello from base"; }
            }
            class Derived < Base {
                makeGreeter() {
                    fun f() { return super.greet(); }
                    return f;
                }
            }
            return Derived().makeGreeter();
        }
        print localInheritance()();
        "#,
        "Dunk in the fryer.\nPipe full of creme patissiere.\nA method\nA method\nhello from base\n",
    );

    assert_compile_error("class A < A {}", "A class can't inherit from itself.");
    assert_compile_error(
        "super.foo();",
        "Can't use 'super' outside of a class.",
    );
    assert_compile_error(
        "class Solo { m() { super.m(); } }",
        "Can't use 'super' in a class with no superclass.",
    );
    assert_runtime_error(
        "var NotAClass = \"nope\"; class Sub < NotAClass {}",
        "Superclass must be a class.",
    );
    assert_runtime_error(
        "class Base {} class Sub < Base { m() { super.missing(); } } Sub().m();",
        "Undefined property 'missing'.",
    );
}

// =========================================================================
// Chapter 26: Garbage Collection
// =========================================================================

#[test]
fn gc_collects_unreachable_and_cyclic_objects() {
    let mut interp = Interpreter::new();
    let mut out = Vec::new();
    let mut err = Vec::new();

    // Create many cyclic instances and temporary strings inside a function, then drop references.
    let source = r#"
        class Node {
            init(name) {
                this.name = name;
                this.other = nil;
            }
        }

        fun makeGarbage() {
            for (var i = 0; i < 100; i = i + 1) {
                var a = Node("a" + "b");
                var b = Node("c" + "d");
                a.other = b;
                b.other = a;
            }
        }

        makeGarbage();
        var survivor = Node("alive");
        print survivor.name;
    "#;

    interp
        .interpret_with_io(source, &mut out, &mut err)
        .expect("Program should run cleanly");
    assert_eq!(String::from_utf8(out).unwrap(), "alive\n");

    let live_before = interp.vm().heap.live_object_count();
    interp.vm_mut().collect_garbage();
    let live_after = interp.vm().heap.live_object_count();

    assert!(
        live_after < live_before,
        "Expected GC to collect cyclic garbage: before={}, after={}",
        live_before,
        live_after
    );
    assert!(interp.vm().heap.gc_collections >= 1);

    // Survivor global must still be intact after GC!
    let mut out2 = Vec::new();
    interp
        .interpret_with_io("print survivor.name;", &mut out2, &mut err)
        .expect("Survivor should remain valid after GC");
    assert_eq!(String::from_utf8(out2).unwrap(), "alive\n");
}

// =========================================================================
// REPL state persistence & error recovery
// =========================================================================

#[test]
fn repl_persists_globals_and_recovers_from_errors() {
    let mut interp = Interpreter::new();
    let mut out = Vec::new();
    let mut err = Vec::new();

    interp
        .interpret_with_io("var x = 10;", &mut out, &mut err)
        .unwrap();
    // Compile error shouldn't corrupt state.
    assert_eq!(
        interp.interpret_with_io("var = ;", &mut out, &mut err),
        Err(InterpretError::CompileError)
    );
    // Runtime error shouldn't corrupt state.
    assert!(matches!(
        interp.interpret_with_io("print x + \"bad\";", &mut out, &mut err),
        Err(InterpretError::RuntimeError(_))
    ));
    // Subsequent valid line still sees global `x`.
    interp
        .interpret_with_io("print x * 2;", &mut out, &mut err)
        .unwrap();
    assert_eq!(String::from_utf8(out).unwrap(), "20\n");
}

// =========================================================================
// Compiler limits & error synchronization
// =========================================================================

#[test]
fn compiler_limits_and_error_recovery() {
    // Multiple errors reported via synchronize().
    let (_, _, stderr) = run_lox("var = 1;\nvar = 2;\n").expect_err("Expected compile errors");
    assert!(stderr.contains("[line 1]"));
    assert!(stderr.contains("[line 2]"));

    // >255 parameters.
    let params = (0..256)
        .map(|i| format!("p{}", i))
        .collect::<Vec<_>>()
        .join(", ");
    assert_compile_error(
        &format!("fun tooMany({}) {{}}", params),
        "Can't have more than 255 parameters.",
    );

    // >255 arguments.
    let args = (0..256).map(|_| "1").collect::<Vec<_>>().join(", ");
    assert_compile_error(
        &format!("fun f() {{}} f({});", args),
        "Can't have more than 255 arguments.",
    );

    // >256 local variables in a function.
    let locals = (0..257)
        .map(|i| format!("var v{} = {};", i, i))
        .collect::<Vec<_>>()
        .join("\n");
    assert_compile_error(
        &format!("fun big() {{\n{}\n}}", locals),
        "Too many local variables in function.",
    );

    // Invalid assignment to `this`.
    assert_compile_error(
        "class Foo { m() { this = 1; } }",
        "Invalid assignment target.",
    );
}

#[test]
fn zoo_benchmark_and_nan_equality() {
    assert_output(
        r#"
        class Zoo {
            init() {
                this.aardvark = 1;
                this.baboon = 1;
                this.cat = 1;
                this.donkey = 1;
                this.elephant = 1;
                this.fox = 1;
            }
            ant() { return this.aardvark; }
            banana() { return this.baboon; }
            tuna() { return this.cat; }
            hay() { return this.donkey; }
            grass() { return this.elephant; }
            mouse() { return this.fox; }
        }

        var zoo = Zoo();
        var sum = 0;
        var i = 0;
        while (i < 100) {
            sum = sum + zoo.ant() + zoo.banana() + zoo.tuna() + zoo.hay() + zoo.grass() + zoo.mouse();
            i = i + 1;
        }
        print sum;

        var nan = 0 / 0;
        print nan == nan;
        print nan != nan;
        "#,
        "600\nfalse\ntrue\n",
    );
}

#[test]
fn cli_binary_file_execution_and_exit_codes() {
    use std::process::Command;

    let bin = env!("CARGO_BIN_EXE_Rux");
    let tmp_dir = std::env::temp_dir();

    // Valid program -> exit 0
    let ok_path = tmp_dir.join("rux_test_ok.lox");
    std::fs::write(&ok_path, "print 1 + 2;\n").unwrap();
    let output = Command::new(bin).arg(&ok_path).output().unwrap();
    assert!(output.status.success());
    assert_eq!(String::from_utf8(output.stdout).unwrap(), "3\n");
    let _ = std::fs::remove_file(&ok_path);

    // Compile error -> exit 65
    let compile_err_path = tmp_dir.join("rux_test_compile_err.lox");
    std::fs::write(&compile_err_path, "var = 1;\n").unwrap();
    let output = Command::new(bin).arg(&compile_err_path).output().unwrap();
    assert_eq!(output.status.code(), Some(65));
    let _ = std::fs::remove_file(&compile_err_path);

    // Runtime error -> exit 70
    let runtime_err_path = tmp_dir.join("rux_test_runtime_err.lox");
    std::fs::write(&runtime_err_path, "print 1 + \"x\";\n").unwrap();
    let output = Command::new(bin).arg(&runtime_err_path).output().unwrap();
    assert_eq!(output.status.code(), Some(70));
    let _ = std::fs::remove_file(&runtime_err_path);

    // Missing file -> exit 74
    let output = Command::new(bin)
        .arg(tmp_dir.join("rux_does_not_exist_12345.lox"))
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(74));
}
