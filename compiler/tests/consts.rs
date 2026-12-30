//! Constants are computed where they are read, so the check runs their initialisers (`check_constants` of `lower.sq`): one that panics
//! or depends on itself is `E0444` at its declaration, read or not, and a `!nopanic` function does not read one whose value is not known.

mod common;

const SLOW: &str = "fn sum(n: Int) -> Int {\n  var s = 0\n  for i in 0..n {\n    s = s.wrap_add(i)\n  }\n  s\n}\n";

/// The messages of the errors `siq check` gives.
fn errors(src: &str) -> Vec<(String, String)> {
    common::findings(src).into_iter().filter(|f| f.0.starts_with('E')).collect()
}

#[test]
fn a_constant_that_panics_is_reported_whether_it_is_read_or_not() {
    for (init, why) in [
        ("1 / 0", "division by zero"),
        ("9223372036854775807 + 1", "overflow"),
        ("[1, 2, 3][5]", "out of bounds"),
        ("1 << 64", "shift"),
        ("half(0)", "division by zero"),
    ] {
        let decl = format!("fn half(n: Int) -> Int {{\n  10 / n\n}}\nconst A: Int = {init}\n");
        for main in ["print(half(2))", "print(half(2) + A)"] {
            let e = errors(&format!("{decl}fn main() {{\n  {main}\n}}\n"));
            assert_eq!(e.len(), 1, "{init}: {e:?}");
            assert!(e[0].0 == "E0444" && e[0].1.contains("`A` cannot be computed") && e[0].1.contains(why), "{init}: {e:?}");
        }
    }
}

/// Only the constant that is wrong is told, not the ones that read it.
#[test]
fn a_constant_that_reads_a_wrong_one_is_not_reported() {
    let e = errors("const B: Int = A + 1\nconst A: Int = 1 / 0\nconst C: List[Int] = [B]\nfn main() {\n  print(C)\n}\n");
    assert_eq!(e.len(), 1, "{e:?}");
    assert!(e[0].1.contains("`A` cannot be computed"), "{e:?}");
}

#[test]
fn a_constant_that_depends_on_itself_is_reported_once() {
    for (src, name) in [
        ("const A: Int = A + 1\n", "A"),
        ("const A: Int = B + 1\nconst B: Int = A + 1\nconst C: Int = A\n", "A"),
        ("const A: Int = f()\nfn f() -> Int {\n  A + 1\n}\n", "A"),
    ] {
        let e = errors(&format!("{src}fn main() {{\n  print(1)\n}}\n"));
        assert_eq!(e.len(), 1, "{src}: {e:?}");
        assert!(e[0].0 == "E0444" && e[0].1.contains(&format!("`{name}` depends on itself")), "{src}: {e:?}");
    }
    // A mention that is not reached is no circle.
    let ok = "const A: Int = f(0)\nfn f(n: Int) -> Int {\n  if n == 0 { 7 } else { A }\n}\nfn main() {\n  print(A)\n}\n";
    assert_eq!(errors(ok), vec![]);
    assert_eq!(common::interp(ok).unwrap(), "7\n");
}

/// O4: what a `!nopanic` function reads cannot panic. A constant that takes too long to compute while checking is accepted, but not there.
#[test]
fn a_nopanic_function_reads_only_constants_that_are_known() {
    let known = format!("{SLOW}const K: Int = sum(100)\nfn f() -> Int !nopanic {{\n  K\n}}\nfn main() {{\n  print(f())\n}}\n");
    assert_eq!(errors(&known), vec![]);
    let long = format!("{SLOW}const K: Int = sum(30000000)\nfn f() -> Int {{\n  K\n}}\nfn main() {{\n  print(1)\n  let _g = f\n}}\n");
    assert_eq!(errors(&long), vec![]);
    let e = errors(&long.replace("-> Int {\n  K", "-> Int !nopanic {\n  K"));
    assert_eq!(e.len(), 1, "{e:?}");
    assert!(e[0].0 == "E0512", "{e:?}");
    let e = errors("const Z: Int = 1 / 0\nfn f() -> Int !nopanic {\n  Z\n}\nfn main() {\n  print(f())\n}\n");
    assert!(e.iter().any(|x| x.0 == "E0444"), "{e:?}");
}

/// M4: the type of a constant comes from its own line. Its readers do not give it one, and the first of them does not give it to the others.
#[test]
fn a_constant_has_the_type_of_its_own_line() {
    let f = "fn ints(xs: List[Int]) -> Int {\n  xs.len()\n}\nfn floats(xs: List[Float]) -> Int {\n  xs.len()\n}\n";
    for (decl, read) in [
        ("const NUMS = [1, 2, 3]", "floats(NUMS)"),
        ("const NUMS = (0, [1, 2, 3])", "floats(NUMS.1)"),
        ("const NUMS = some([1])", "floats(NUMS.unwrap_or([]))"),
        ("const NUMS = Map.of([(\"a\", [1])])", "floats(NUMS.get(\"a\").unwrap_or([]))"),
        ("const NUMS = [1, 2].map(|x| x * 2)", "floats(NUMS)"),
        ("const NUMS = twice(1)\nfn twice[T](x: T) -> List[T] {\n  [x, x]\n}", "floats(NUMS)"),
        ("const NUMS = ALIAS\nconst ALIAS = [1, 2]", "floats(NUMS)"),
        ("const NUMS = [1.5, 2]", "ints(NUMS)"),
    ] {
        for order in [format!("{decl}\n{f}"), format!("{f}{decl}\n")] {
            let e = errors(&format!("{order}fn main() {{\n  print({read})\n}}\n"));
            assert_eq!(e.iter().map(|x| x.0.as_str()).collect::<Vec<_>>(), ["E0400"], "{decl}: {e:?}");
        }
    }
    let d = common::check_json(&format!("{f}const NUMS = [1, 2]\nfn main() {{\n  print(floats(NUMS))\n}}\n"));
    assert!(d[0].to_json().contains("const NUMS: List[Float] = .."), "{}", d[0].to_json());
    // A constant that stands behind the one that reads it is typed first, in a list, a tuple or a call.
    let ok = "const Z = [W]\nconst S = K + 1\nconst P = (Z, [none, some(K)], M.len())\nconst W = 1.5\nconst K = L[0]\nconst L = [2, 3]\nconst M = [[], [1]]\nconst F = |s: Str| s.upper()\n\
              fn main() {\n  print(\"{Z} {S} {P.0} {P.1} {P.2} {F(\"a\")}\")\n}\n";
    assert_eq!(errors(ok), vec![]);
    assert_eq!(common::interp(ok).unwrap(), "[1.5] 3 [1.5] [none, some(2)] 2 A\n");
}

/// A type with an open part is an error at the constant, not at one of its readers, with the type to write when they agree.
#[test]
fn a_constant_whose_type_is_open_is_refused_with_the_type_its_readers_agree_on() {
    let f = "fn ints(xs: List[Int]) -> Int {\n  xs.len()\n}\nfn words(xs: List[Str]) -> Int {\n  xs.len()\n}\nfn pick(r: Res[Int, Str]) -> Int {\n  r.unwrap_or(0)\n}\n";
    for (init, read, fix) in [
        ("[]", "ints(C)", Some(":List[Int]")),
        ("[]", "words(C) + words(C + [\"a\"])", Some(":List[Str]")),
        ("[]", "ints(C) + words(C)", None),
        ("[]", "C.len()", None),
        ("[]", "1", None),
        ("none", "C.unwrap_or(3)", Some(":Opt[Int]")),
        ("ok(1)", "pick(C)", Some(":Res[Int, Str]")),
        ("|x| x", "C(1)", Some(":|Int| -> Int")),
        ("|x| x", "C(1) + C(\"a\").len()", None),
        ("Ptr.null()", "1", None),
        ("([], 1)", "ints(C.0)", Some(":(List[Int], Int)")),
    ] {
        for order in 0..2 {
            let main = format!("fn main() {{\n  print({read})\n}}\n");
            let decl = format!("const C = {init}\n");
            let src = if order == 0 { format!("{decl}{f}{main}") } else { format!("{main}{f}{decl}") };
            let d: Vec<_> = common::check_json(&src).into_iter().filter(|d| d.get("severity").and_then(|s| s.as_str()) == Some("error")).collect();
            assert_eq!(d.len(), 1, "{init}, {read}: {:?}", d.iter().map(|d| d.to_json()).collect::<Vec<_>>());
            assert_eq!(d[0].get("code").and_then(|c| c.as_str()), Some("E0489"), "{init}, {read}");
            let at = d[0].get("at").and_then(|a| a.get("offset")).and_then(|o| o.as_i64()).unwrap() as usize;
            assert_eq!(at, src.find(&decl).unwrap() + "const C = ".len(), "{init}, {read}");
            let told = d[0].get("fix").and_then(|f| f.as_array()).is_some_and(|f| !f.is_empty());
            assert_eq!(told.then(|| common::first_fix(&d[0])).as_deref(), fix, "{init}, {read}");
            if let Some(ty) = fix {
                let fixed = src.replace("const C =", &format!("const C{ty} ="));
                assert_eq!(errors(&fixed), vec![], "{fixed}");
            }
        }
    }
}

/// What is open in a constant because it reads one that is open is told at that one alone.
#[test]
fn a_constant_that_reads_one_whose_type_is_open_is_not_reported() {
    for src in ["const E = []\nconst A = [E]\nconst B = (1, A)\n", "const B = (1, A)\nconst A = [E]\nconst E = []\n"] {
        let d = common::check_json(&format!("{src}fn main() {{\n  print(1)\n}}\n"));
        assert_eq!(d.len(), 1, "{:?}", d.iter().map(|d| d.to_json()).collect::<Vec<_>>());
        let at = d[0].get("at").and_then(|a| a.get("offset")).and_then(|o| o.as_i64()).unwrap() as usize;
        assert_eq!(at, src.find("const E = ").unwrap() + "const E = ".len());
    }
}

/// Types that need each other have none: one error for the circle, whichever constant is reached first, and nothing about its readers.
#[test]
fn constants_whose_types_need_each_other_are_one_error() {
    for src in ["const A = [B]\nconst B = [C]\nconst C = [A]\nconst D = (1, A)\n", "const D = (1, A)\nconst C = [A]\nconst A = [B]\nconst B = [C]\n", "const A = B\nconst D = B\nconst B = (A, C)\nconst C = [B]\n"] {
        let e = errors(&format!("{src}fn main() {{\n  let x: Str = D\n  print(x)\n}}\n"));
        assert_eq!(e.iter().filter(|x| x.0 == "E0444").count(), 1, "{src}: {e:?}");
    }
}

/// The bounds of the integer arguments of a call are judged in the item that makes the call: in a `test`, a constant or an invariant they waited for the next function,
/// whose own `where` then counted as if it stood there (the invariant below passed when `wide` followed it).
#[test]
fn a_bound_of_a_call_outside_a_function_is_judged_there() {
    let v = "struct V[const N: Int] {\n  x: Int\n}\n";
    let s = "struct S[const N: Int] {\n  v: V[N]\n  invariant wide(v)\n}\n";
    let wide = "fn wide[const N: Int](v: V[N]) -> Bool where N >= 4 {\n  v.x >= 0\n}\n";
    let main = "fn main() {\n  print(1)\n}\n";
    for src in [[v, s, wide, main], [v, s, main, wide], [wide, v, main, s]] {
        let e = errors(&src.concat());
        assert_eq!(e.iter().map(|x| x.0.as_str()).collect::<Vec<_>>(), ["E0521"], "{}: {e:?}", src.concat());
    }
    let f = "struct V[const N: Int] {\n  x: Int\n}\nfn wide[const N: Int](v: V[N]) -> Int where N >= 4 {\n  v.x + N\n}\nfn main() {\n  print(1)\n}\n";
    for item in ["test \"t\" {\n  assert wide(V[2] { x: 1 }) == 3\n}\n", "const A = wide(V[2] { x: 1 })\n"] {
        for src in [format!("{f}{item}"), format!("{item}{f}")] {
            let e = errors(&src);
            assert_eq!(e.iter().map(|x| x.0.as_str()).collect::<Vec<_>>(), ["E0521"], "{src}: {e:?}");
        }
        assert_eq!(errors(&format!("{f}{}", item.replace('2', "4").replace("== 3", "== 5"))), vec![]);
    }
}

/// The same between the modules of a package: a constant of another module that no function has typed yet, and one that is open there.
#[test]
fn a_constant_of_another_module_has_the_type_of_its_own_line() {
    let dir = common::scratch("const_mods");
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(dir.join("siq.toml"), "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2027\"\n").unwrap();
    std::fs::write(dir.join("src/n.sq"), "pub const HALF = [0.5]\npub const NONE_YET = []\n").unwrap();
    std::fs::write(dir.join("src/m.sq"), "use pkg.n\npub const ROWS = [COPY, [2.0]]\nconst COPY = n.HALF\npub const NUMS = [1, 2]\n").unwrap();
    let main = |read: &str| format!("use pkg.m\nuse pkg.n\nfn floats(xs: List[Float]) -> Int {{\n    xs.len()\n}}\nfn main() {{\n    print({read})\n}}\n");
    let codes = |read: &str| {
        std::fs::write(dir.join("src/main.sq"), main(read)).unwrap();
        let o = common::siq_in(&dir, &["check", "--json", "."]);
        let mut out = vec![];
        for part in o.stdout.split("\"code\":\"").skip(1) {
            out.push(part[..5].to_string());
        }
        out
    };
    assert_eq!(codes("floats(m.NUMS) + n.NONE_YET.len()"), ["E0400", "E0489"]);
    assert_eq!(codes("floats(n.NONE_YET)"), ["E0489"]);
    // A struct of the main file has no name in the module: the type is told, and no fix is offered.
    let given = "use pkg.n\nstruct P {\n    a: Int\n}\nfn first(xs: List[P]) -> Int {\n    xs[0].a\n}\nfn main() {\n    print(first(n.NONE_YET))\n}\n";
    std::fs::write(dir.join("src/main.sq"), given).unwrap();
    let o = common::siq_in(&dir, &["check", "--json", "."]);
    assert!(o.stdout.contains("its readers want `List[P]`") && !o.stdout.contains("\"with\""), "{}", o.stdout);
    std::fs::write(dir.join("src/n.sq"), "pub const HALF = [0.5]\npub const NONE_YET: List[Float] = []\n").unwrap();
    assert_eq!(codes("floats(m.ROWS[0]) + floats(m.ROWS[1]) + floats(n.NONE_YET)"), Vec::<String>::new());
    let _ = std::fs::remove_dir_all(&dir);
}

/// A constant without a type in the places that are compiled apart: behind a wait, in a closure, in a task, in a loop that waits, from another module. When the type travelled open, the pass that
/// takes a waiting function apart met `List[?3]` where the value was a `List[Int]` (E0900).
#[test]
fn a_constant_has_its_type_behind_a_wait_in_closures_tasks_and_other_modules() {
    let consts = "const XS = [1, 2, 3]\nconst FS = [1.5]\nconst T = (1, \"a\")\nconst O = some(2)\nconst M = [(1, \"x\"), (2, \"y\")]\nconst D = Map.of([(\"k\", 4)])\n";
    let uses = "fn direct() -> Int !async {
    task.yield_now()
    XS[1] + M[1].0 + T.0 + @O.unwrap_or(0) + @D.get(\"k\").unwrap_or(0)
}

fn looped() -> Int !async {
    var s = 0
    for x in XS {
        task.yield_now()
        s += x
    }
    s
}

fn closures() -> List[Int] !async {
    let f = |n: Int| XS.map(|x| x * n)
    task.yield_now()
    f(2) + XS.filter(|x| x > 1)
}

fn tasks() -> Int !async {
    task.scope(|s| {
        let a = s.spawn(|| XS.sum())
        let b = s.spawn(|| {
            task.yield_now()
            XS[0] + M[1].0
        })
        a.join() + b.join()
    })
}

fn picked(i: Int) -> List[Int] !async {
    task.yield_now()
    let v = if i > 0 { XS } else { [7] }
    task.yield_now()
    v
}

fn shown() -> Str !async {
    task.yield_now()
    \"{XS} {FS} {T} {M} {XS == [1, 2, 3]}\"
}
";
    let main = "fn main() !async {\n    print(direct())\n    print(looped())\n    print(closures())\n    print(tasks())\n    print(picked(1))\n    print(shown())\n}\n";
    let want = "11\n6\n[2, 4, 6, 2, 3]\n9\n[1, 2, 3]\n[1, 2, 3] [1.5] (1, \"a\") [(1, \"x\"), (2, \"y\")] true\n";
    let dir = common::scratch("const_wait");
    std::fs::create_dir_all(dir.join("pkg/src")).unwrap();
    std::fs::write(dir.join("pkg/siq.toml"), "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2027\"\n").unwrap();
    let here = uses.replace('@', "");
    std::fs::write(dir.join("first.sq"), format!("use std.task\n{consts}{here}{main}")).unwrap();
    std::fs::write(dir.join("last.sq"), format!("use std.task\n{main}{here}{consts}")).unwrap();
    std::fs::write(dir.join("pkg/src/m.sq"), consts.replace("const ", "pub const ")).unwrap();
    let mut away = uses.replace('@', "m.");
    for n in ["XS", "FS", "T.", "T}", "M[", "M}"] {
        away = away.replace(n, &format!("m.{n}"));
    }
    std::fs::write(dir.join("pkg/src/main.sq"), format!("use std.task\nuse pkg.m\n{away}{main}")).unwrap();
    for file in ["first.sq", "last.sq", "pkg"] {
        for flags in [vec!["--opt=none", "--verify"], vec!["--opt=all", "--verify"]] {
            let source = if file == "pkg" { "pkg/src/main.sq" } else { file };
            let o = common::siq_in(&dir, &[vec!["sir", source], flags.clone()].concat());
            assert_eq!(o.status, 0, "{file} {flags:?}: {}{}", o.stdout, o.stderr);
            assert!(!common::has_open_type(&o.stdout), "{file} {flags:?}: {}", o.stdout);
        }
        let o = common::siq_in(&dir, &["run", file]);
        assert_eq!((o.status, o.stdout.replace("\r\n", "\n").as_str()), (0, want), "{file}: {}", o.stderr);
        for flag in ["--verify", "--no-opt"] {
            let o = common::siq_in(&dir, &["build", file, flag, "-o", "made.exe"]);
            assert_eq!(o.status, 0, "{file} {flag}: {}{}", o.stdout, o.stderr);
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// A long chain of constants, each of which needs the next, is checked without a call for each (4000 of them overflowed the stack), and one that closes to a circle is still refused.
#[test]
fn a_long_chain_of_constants_in_reverse_order_is_checked() {
    let chain = |n: usize, last: &str| (0..n - 1).map(|i| format!("const C{i} = C{}\n", i + 1)).collect::<String>() + &format!("const C{} = {last}\nfn main() {{\n    print(C0 + 1)\n}}\n", n - 1);
    assert_eq!(errors(&chain(5000, "1")), []);
    let e = errors(&chain(50, "C7"));
    assert_eq!(e.iter().map(|x| x.0.as_str()).collect::<Vec<_>>(), ["E0444"], "{e:?}");
}
