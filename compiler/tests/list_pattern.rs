//! List patterns (`[]`, `[a, b]`, `[x, ..r]`, `[a, .., z]`; semantics EV7): the same output from the interpreter and native code, the
//! exhaustiveness and `let` findings, `!noalloc` refusing the copy of `..r`, and the formatter keeping them.
mod common;

use std::process::Command;

fn siq(args: &[&str]) -> common::Out {
    common::out_of(common::output_within(Command::new(common::siq()).args(args)).unwrap())
}

fn path(p: &std::path::Path) -> &str {
    p.to_str().unwrap()
}

const WANT: &str = "none\noff 3\nother\non\na +2 b,c\n-1\n7\n104\n-1\n-2\n125\n4\n8\n2\n0\n101\n5\n0\n-1\n2\n33";

fn program() -> std::path::PathBuf {
    common::root().join("compiler/tests/list_pattern/run.sq")
}

#[test]
fn the_interpreter_and_native_code_print_the_same() {
    let dir = common::scratch("list_pattern_run");
    for extra in [&[][..], &["--no-opt"][..]] {
        let mut args = vec!["run", path(&program())].into_iter().map(String::from).collect::<Vec<_>>();
        args.extend(extra.iter().map(|s| s.to_string()));
        let out = siq(&args.iter().map(String::as_str).collect::<Vec<_>>());
        assert_eq!(out.status, 0, "{}{}", out.stdout, out.stderr);
        assert_eq!(out.stdout.trim(), WANT, "{extra:?}");
    }
    for extra in [&[][..], &["--check-leaks"][..], &["--no-opt"][..]] {
        let exe = dir.join(if cfg!(windows) { "p.exe" } else { "p" });
        let (file, out_path) = (program(), exe.clone());
        let mut args = vec!["build", path(&file), "-o", path(&out_path)];
        args.extend_from_slice(extra);
        let built = siq(&args);
        assert_eq!(built.status, 0, "{}{}", built.stdout, built.stderr);
        let out = common::out_of(common::output_within(&mut Command::new(&exe)).unwrap());
        assert_eq!(out.status, 0, "{extra:?}: {}{}", out.stdout, out.stderr);
        assert_eq!(out.stdout.trim(), WANT, "{extra:?}");
    }
}

fn codes(src: &str) -> Vec<String> {
    common::codes(src)
}

#[test]
fn a_match_that_misses_a_length_or_an_element_is_reported() {
    let dir = common::scratch("list_pattern_check");
    let file = dir.join("p.sq");
    std::fs::write(
        &file,
        "fn a(xs: List[Int]) -> Int {\n    match xs {\n        [] => 0,\n        [x, y] => x + y,\n        [_, _, _, ..] => 3,\n    }\n}\nfn b(xs: List[Bool]) -> Int {\n    match xs {\n        [true, ..] => 0,\n        [.., false] => 3,\n        [] => 1,\n    }\n}\nfn main() {\n    print(a([]) + b([]))\n}\n",
    )
    .unwrap();
    let out = siq(&["check", path(&file)]);
    let text = format!("{}{}", out.stdout, out.stderr);
    assert!(text.contains("`[_]` not covered"), "{text}");
    assert!(text.contains("`[false, .., true]` not covered"), "{text}");
    let fixed = siq(&["fix", "--all", path(&file)]);
    assert_eq!(fixed.status, 0, "{}{}", fixed.stdout, fixed.stderr);
    let again = siq(&["check", path(&file)]);
    assert!(!format!("{}{}", again.stdout, again.stderr).contains("E0430"), "{}{}", again.stdout, again.stderr);
}

#[test]
fn the_other_findings_of_a_list_pattern() {
    let has = |src: &str, code: &str| {
        let found = codes(src);
        assert!(found.iter().any(|c| c == code), "{code} not in {found:?} for {src}");
    };
    has("fn main() {\n    let [a, b] = [1, 2]\n    print(a + b)\n}\n", "E0431");
    has("fn main() {\n    match [1] {\n        [] => print(0),\n        [..] => print(1),\n        [_] => print(2),\n    }\n}\n", "W0002");
    has("fn main() {\n    match [1] {\n        [.., ..] => print(1),\n        _ => print(2),\n    }\n}\n", "E0109");
    has("fn main() {\n    match \"abc\" {\n        [a] => print(1),\n        _ => print(2),\n    }\n}\n", "E0412");
    has("fn f(xs: List[Int]) -> List[Int] !noalloc {\n    match xs {\n        [_, ..r] => r,\n        [] => xs,\n    }\n}\nfn main() {\n    print(f([1]).len())\n}\n", "E0511");
    // Without a binding nothing is copied.
    assert!(codes("fn f(xs: List[Int]) -> Int !noalloc {\n    match xs {\n        [a, .., b] => a + b,\n        [..] => 0,\n    }\n}\nfn main() {\n    print(f([1, 2]))\n}\n").is_empty());
    // A `[x]` arm of a match does not mean that the list has one element to the prover (the negation of an arm is not assumed).
    assert!(codes("fn f(xs: List[Int]) -> Int !nopanic {\n    match xs {\n        [_] => 0,\n        _ => xs[0],\n    }\n}\nfn main() {\n    print(f([1, 2]))\n}\n").iter().any(|c| c == "E0512"));
}

#[test]
fn the_formatter_keeps_a_list_pattern() {
    let dir = common::scratch("list_pattern_fmt");
    let file = dir.join("p.sq");
    std::fs::write(&file, "fn main() {\n    match [1, 2] {\n        [] => print(0),\n        [a,  ..  , b] => print(a + b),\n        [x, ..rest] => print(x + rest.len()),\n    }\n}\n").unwrap();
    let f = siq(&["fmt", path(&file)]);
    assert_eq!(f.status, 0, "{}{}", f.stdout, f.stderr);
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(text.contains("[a,..,b]") && text.contains("[x,..rest]"), "{text}");
    assert_eq!(siq(&["fmt", "--check", path(&file)]).status, 0);
    let out = siq(&["run", path(&file)]);
    assert_eq!(out.stdout.trim(), "3", "{}{}", out.stdout, out.stderr);
}
