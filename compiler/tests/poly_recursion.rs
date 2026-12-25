//! A generic function whose instances grow without end is E0114, a type that doubles (`(T, T)`) and calls that double in number too: it is refused
//! long before memory is short.
//! On unix the compiler runs under a memory limit, so that a regression fails the test and not the machine.

mod common;

use std::process::Command;

const CASES: [(&str, &str, bool); 14] = [
    (
        "doubling_derived",
        "@derive(Eq, Show, Hash, Ord)\nenum Nest[T] {\n    Nil\n    Cons(T, Nest[(T, T)])\n}\nfn main() {\n    let n = Nest.Cons(1, Nest.Nil)\n    print(n == n)\n    print(n)\n}\n",
        false,
    ),
    (
        "doubling_data",
        "enum Nest[T] {\n    Nil\n    Cons(T, Nest[(T, T)])\n}\nfn depth[T](n: Nest[T]) -> Int {\n    match n {\n        Nil => 0\n        Cons(_, r) => 1 + depth(r)\n    }\n}\nfn main() {\n    print(depth(Nest.Cons(1, Nest.Nil)))\n}\n",
        false,
    ),
    ("doubling_argument", "fn f[T](x: T, n: Int) -> Int {\n    if n == 0 {\n        0\n    } else {\n        f((x, x), n - 1)\n    }\n}\nfn main() {\n    print(f(1, 3))\n}\n", false),
    (
        "doubling_through_two",
        "struct P[A, B] {\n    a: A\n    b: B\n}\nfn f[T](x: T, n: Int) -> Int {\n    if n == 0 {\n        0\n    } else {\n        g(P { a: x, b: x }, n - 1)\n    }\n}\nfn g[U](y: U, n: Int) -> Int {\n    f(y, n)\n}\nfn main() {\n    print(f(1, 3))\n}\n",
        false,
    ),
    ("one_more_list", "fn f[T](x: T, n: Int) -> Int {\n    if n == 0 {\n        0\n    } else {\n        f([x], n - 1)\n    }\n}\nfn main() {\n    print(f(1, 3))\n}\n", false),
    ("swapped", "fn f[A, B](a: A, b: B, n: Int) -> Int {\n    if n == 0 {\n        0\n    } else {\n        f(b, a, n - 1)\n    }\n}\nfn main() {\n    print(f(1, \"x\", 3))\n}\n", true),
    ("fixed", "fn f[T](x: T, n: Int) -> Int {\n    if n == 0 {\n        0\n    } else {\n        f((1, 2), n - 1)\n    }\n}\nfn main() {\n    print(f(true, 3))\n}\n", true),
    ("two_growing_calls", "fn f[T](x: T, n: Int) -> Int {\n    if n == 0 {\n        0\n    } else {\n        f(some(x), n - 1) + f(|y: Int| x, n - 1)\n    }\n}\nfn main() {\n    print(f(1, 3))\n}\n", false),
    ("mutual", "fn a[T](x: T, n: Int) -> Int {\n    if n > 0 {\n        b([x], n - 1)\n    } else {\n        0\n    }\n}\nfn b[T](x: T, n: Int) -> Int {\n    a(x, n)\n}\nfn main() {\n    print(a(1, 3))\n}\n", false),
    ("a_method", "struct B[T] {\n    v: T\n}\nimpl[T] B[T] {\n    fn go(self, n: Int) -> Int {\n        if n == 0 {\n            0\n        } else {\n            B { v: [self.v] }.go(n - 1)\n        }\n    }\n}\nfn main() {\n    print(B { v: 1 }.go(3))\n}\n", false),
    // The calls go through a trait method of a generic receiver: only the limits of a build see it, and they stop both branches.
    ("through_a_trait", "trait Go {\n    fn go(self, n: Int) -> Int\n}\nstruct B[T] {\n    v: T\n}\nstruct C[T] {\n    v: T\n}\nimpl Go for Int {\n    fn go(self, n: Int) -> Int {\n        n\n    }\n}\nimpl[T: Go] Go for B[T] {\n    fn go(self, n: Int) -> Int {\n        if n == 0 {\n            0\n        } else {\n            f(B { v: self }, n - 1) + f(C { v: self }, n - 1)\n        }\n    }\n}\nimpl[T: Go] Go for C[T] {\n    fn go(self, n: Int) -> Int {\n        f(B { v: self }, n)\n    }\n}\nfn f[T: Go](x: T, n: Int) -> Int {\n    x.go(n)\n}\nfn main() {\n    print(f(B { v: 1 }, 3))\n}\n", false),
    // A function type that grows stays one bracket deep and short: the limit on the instances of one function stops it.
    ("a_growing_closure_type", "trait Go {\n    fn go(self, n: Int) -> Int\n}\nstruct B[T] {\n    v: T\n}\nimpl[T] Go for B[T] {\n    fn go(self, n: Int) -> Int {\n        if n == 0 {\n            0\n        } else {\n            f(B { v: |_y: Int| self.v }, n - 1)\n        }\n    }\n}\nfn f[X: Go](x: X, n: Int) -> Int {\n    x.go(n)\n}\nfn main() {\n    print(f(B { v: 1 }, 3))\n}\n", false),
    ("an_argument_that_shrinks_back", "fn f[A, B](a: List[A], b: List[B], n: Int) -> Int {\n    if n == 0 {\n        return a.len() + b.len()\n    }\n    f([1], [a], 0)\n}\nfn main() {\n    print(f([\"x\"], [1.5], 1))\n}\n", true),
    ("never_called", "fn f[T](x: T, n: Int) -> Int {\n    if n == 0 {\n        0\n    } else {\n        f([x], n - 1)\n    }\n}\nfn main() {\n    print(1)\n}\n", true),
];

#[test]
fn a_doubling_type_is_refused_and_a_finite_one_is_not() {
    let dir = common::scratch("poly-recursion");
    for (name, source, finite) in CASES {
        std::fs::write(dir.join(format!("{name}.sq")), source).unwrap();
        // `check` and `build` say the same, except where the way back is a trait method or a derived function: only a build sees that.
        let verbs: &[&str] = if ["through_a_trait", "doubling_derived", "a_growing_closure_type"].contains(&name) { &["build"] } else { &["check", "build"] };
        for verb in verbs {
            let siq = common::siq();
            let file = format!("{name}.sq");
            let out = format!("{name}.out");
            let mut args = vec![*verb, &file];
            if *verb == "build" {
                args.extend(["-o", &out]);
            }
            let mut cmd = if cfg!(unix) {
                let mut c = Command::new("sh");
                c.args(["-c", "ulimit -v 3000000; exec \"$0\" \"$@\""]).arg(&siq).args(&args);
                c
            } else {
                let mut c = Command::new(&siq);
                c.args(&args);
                c
            };
            let o = common::output_within(cmd.current_dir(&dir)).unwrap();
            let said = common::text(&o.stderr);
            if finite {
                assert!(o.status.success(), "{verb} {name}: {said}");
            } else {
                assert_eq!(o.status.code(), Some(1), "{verb} {name}: {said}");
                assert!(said.contains("E0114"), "{verb} {name}: {said}");
            }
        }
    }
}
