//! A generic function that makes, reads or writes the memory of a `Ptr[T]` and is given a type with no form there (`Str`, a list, a tuple). `siq check`
//! said ok and `run` and `build` stopped at "cannot be stored through a pointer", or only when the code was reached. It is E0307 at the call that gives the type.

mod common;

const STORE: &str = r#"fn store[T](v: T) -> T !unsafe {
    unsafe {
        let p: Ptr[T] = Ptr.alloc(1)
        p.write(v)
        let r = p.read()
        p.free()
        r
    }
}

"#;

/// What the program is, the type it must be refused for, and its text after `STORE`.
const REFUSED: &[(&str, &str, &str)] = &[
    ("a call", "Str", r#"fn main() !unsafe {
    print(store("a"))
}
"#),
    ("a generic function between, a list", "List[Int]", r#"fn two[A](a: A) -> A !unsafe {
    store(a)
}

fn main() !unsafe {
    print(two([1, 2]))
}
"#),
    ("a tuple of the parameter", "(Int, Int)", r#"fn two[A](a: A) -> (A, Int) !unsafe {
    store((a, 1))
}

fn main() !unsafe {
    print(two(1).1)
}
"#),
    ("the function as a value", "Str", r#"fn main() !unsafe {
    let f = store[Str]
    print(f("a"))
}
"#),
    ("a closure", "Str", r#"fn main() !unsafe {
    print(["a"].map(|s| store(s)).len())
}
"#),
    ("a method of a generic struct", "Str", r#"struct Cell[T] {
    p: Ptr[T]
}

impl[T] Cell[T] {
    fn at(self) -> T !unsafe {
        unsafe {
            self.p.read()
        }
    }
}

fn main() !unsafe {
    let c: Cell[Str] = Cell { p: Ptr.null() }
    if not c.p.is_null() {
        print(c.at())
    }
}
"#),
    ("an `Opt`", "Opt[Int]", r#"fn main() !unsafe {
    print(store(some(1)).is_some())
}
"#),
    ("an offset alone", "Str", r#"fn far[T](p: Ptr[T]) -> Ptr[T] !unsafe {
    unsafe {
        p.offset(1)
    }
}

fn main() !unsafe {
    let p: Ptr[Str] = Ptr.null()
    print(far(p).is_null())
}
"#),
    ("a method behind a bound", "Str", r#"trait Keep {
    fn keep(self) -> Int !unsafe
}

struct Box[T] {
    v: T
}

impl[T] Keep for Box[T] {
    fn keep(self) -> Int !unsafe {
        unsafe {
            let p: Ptr[T] = Ptr.alloc(1)
            p.write(self.v)
            p.free()
        }
        1
    }
}

fn go[K: Keep](k: K) -> Int !unsafe {
    k.keep()
}

fn main() !unsafe {
    print(go(Box { v: "a" }))
}
"#),
    ("a method behind a `dyn`", "Str", r#"trait Keep {
    fn keep(self) -> Int !unsafe
}

struct Box[T] {
    v: T
}

impl[T] Keep for Box[T] {
    fn keep(self) -> Int !unsafe {
        unsafe {
            let p: Ptr[T] = Ptr.alloc(1)
            p.write(self.v)
            p.free()
        }
        1
    }
}

fn main() !unsafe {
    let d = Box { v: "a" }.to[dyn Keep]()
    print(d.keep())
}
"#),
    ("a default body, for `Self`", "Str", r#"trait Keep {
    fn keep(self) -> Int !unsafe {
        unsafe {
            let p: Ptr[Self] = Ptr.alloc(1)
            p.write(self)
            p.free()
        }
        1
    }
}

impl Keep for Str {}

fn main() !unsafe {
    print("a".keep())
}
"#),
    ("a `dyn` of two traits", "Str", r#"trait Other {
    fn other(self) -> Int {
        2
    }
}

impl[T] Other for Box[T] {}

trait Keep {
    fn keep(self) -> Int !unsafe
}

struct Box[T] {
    v: T
}

impl[T] Keep for Box[T] {
    fn keep(self) -> Int !unsafe {
        unsafe {
            let p: Ptr[T] = Ptr.alloc(1)
            p.write(self.v)
            p.free()
        }
        1
    }
}

fn main() !unsafe {
    let d = Box { v: "a" }.to[dyn Keep + Other]()
    print(d.keep())
}
"#),
];

const ACCEPTED: &[(&str, &str, &str)] = &[
    ("numbers, `Bool`, `Char` and a C struct", "1 true 1.5 c 2\n", r#"@layout(c)
struct P {
    a: I32
    b: I32
}

fn main() !unsafe {
    print("{store(1)} {store(true)} {store(1.5)} {store('c')} {store(P { a: 1, b: 2 }).b}")
}
"#),
    ("a pointer to bytes beside a `T` that is not stored", "a 3\n", r#"struct H[T] {
    p: Ptr[U8]
    v: T
}

impl[T] H[T] {
    fn get(self) -> T {
        self.v
    }
}

fn put[T](x: T) -> Int !unsafe {
    unsafe {
        let p: Ptr[U8] = Ptr.alloc(1)
        p.write(3)
        let n = p.read().to[Int]()
        p.free()
        n
    }
}

fn main() !unsafe {
    print("{H { p: Ptr.null(), v: "a" }.get()} {put("x")}")
}
"#),
    ("a function that calls itself", "7\n", r#"fn deep[T](n: Int, v: T) -> T !unsafe {
    if n == 0 { store(v) } else { deep(n - 1, v) }
}

fn main() !unsafe {
    print(deep(3, 7))
}
"#),
];

#[test]
fn a_type_with_no_form_in_raw_memory_is_refused_where_it_is_given() {
    for (what, ty, rest) in REFUSED {
        let found: Vec<(String, String)> = common::findings(&format!("{STORE}{rest}")).into_iter().filter(|(c, _)| c.starts_with('E')).collect();
        assert_eq!(found.len(), 1, "{what}: {found:?}");
        assert!(found[0].0 == "E0307" && found[0].1.starts_with(&format!("a `{ty}` cannot be stored through a pointer")), "{what}: {found:?}");
    }
}

#[test]
fn a_type_with_a_form_there_runs() {
    for (what, want, rest) in ACCEPTED {
        let src = format!("{STORE}{rest}");
        let errors: Vec<String> = common::codes(&src).into_iter().filter(|c| c.starts_with('E')).collect();
        assert_eq!(errors, Vec::<String>::new(), "{what}");
        assert_eq!(common::interp(&src).unwrap(), *want, "{what}");
    }
}
