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
