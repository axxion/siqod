//! A generic function whose instances grow without end is E0114, a type that doubles (`(T, T)`) too: it is refused long before memory is short.
//! On unix the compiler runs under a memory limit, so that a regression fails the test and not the machine.

mod common;

use std::process::Command;

const CASES: [(&str, &str, bool); 7] = [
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
];

#[test]
fn a_doubling_type_is_refused_and_a_finite_one_is_not() {
    let dir = common::scratch("poly-recursion");
    for (name, source, finite) in CASES {
        std::fs::write(dir.join(format!("{name}.sq")), source).unwrap();
        let siq = common::siq();
        let file = format!("{name}.sq");
        let out = format!("{name}.out");
        let mut cmd = if cfg!(unix) {
            let mut c = Command::new("sh");
            c.args(["-c", "ulimit -v 3000000; exec \"$0\" build \"$1\" -o \"$2\""]).arg(&siq).args([&file, &out]);
            c
        } else {
            let mut c = Command::new(&siq);
            c.args(["build", &file, "-o", &out]);
            c
        };
        let o = common::output_within(cmd.current_dir(&dir)).unwrap();
        let said = common::text(&o.stderr);
        if finite {
            assert!(o.status.success(), "{name}: {said}");
        } else {
            assert_eq!(o.status.code(), Some(1), "{name}: {said}");
            assert!(said.contains("E0114"), "{name}: {said}");
        }
    }
}
