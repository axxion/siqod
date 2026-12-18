//! 9.703: `with NAME = value { }` where NAME is no library module binds NAME for the block and runs the value's `exit` on every way out of it
//! (the std library documents `with t = fs.temp_file().unwrap() { .. }`; the form was an E0200). A handler module as the name keeps replacing an effect
//! (`with_handlers.rs`). One sentence tells them apart: a NAME that is the name of a library module (`use std.fs` or `use std.fs as files`, and `fs`, `net`, `time`,
//! `rand`, `web`, `io` by their own names) replaces an effect (E0474 for a module with nothing to take its place), any other NAME is bound to the value.

mod common;

fn run(src: &str) -> String {
    common::interp(src).unwrap_or_else(|e| panic!("trapped: {e}"))
}

#[test]
fn the_program_of_the_library_tests_runs_the_same_everywhere() {
    let out = run(include_str!("lib/with_named.sq"));
    assert_eq!(out, include_str!("lib/with_named.out").replace("\r\n", "\n"));
}

#[test]
fn the_reported_programs_check_and_run() {
    let src = "use std.fs\nfn main() !fs !env {\n  with t = fs.temp_file().unwrap() {\n    print(t.path().len() > 0)\n  }\n}\n";
    assert!(common::check(src).0, "{}", common::check(src).1);
    assert_eq!(run(src), "true\n");
    // The second report: a file that does not exist is an `err`, and `unwrap` of it traps; the form itself checks.
    let src = "use std.fs\nfn main() !fs {\n  with f = fs.open(\"x\").unwrap() {\n  }\n}\n";
    assert!(common::check(src).0, "{}", common::check(src).1);
}

#[test]
fn the_name_of_a_handler_module_is_a_handler_and_any_other_is_a_binding() {
    // A handler by its alias.
    let src = "use std.fs as files\nfn main() {\n  with files = files.memory() {\n    let _w = files.write_text(\"/a\", \"1\")\n    print(files.exists(\"/a\"))\n  }\n}\n";
    assert_eq!(run(src), "true\n");
    // Not a module: a value of a type with `exit` is a scope under any other name. A library module that has nothing to take its place keeps its own error (E0474).
    let src = "use std.json\nstruct G {\n  n: Int\n}\nimpl Scope for G {\n  fn exit(mut self) !stdio {\n    print(\"exit {self.n}\")\n  }\n}\nfn mk() -> G {\n  G { n: 3 }\n}\nfn main() !stdio {\n  with cache = mk() {\n    print(\"in {cache.n}\")\n  }\n}\n";
    assert_eq!(run(&src), "in 3\nexit 3\n");
    let src = src.replace("cache", "json");
    assert!(common::codes(&src).iter().any(|c| c == "E0474"), "{:?}", common::codes(&src));
}

#[test]
fn a_value_that_is_no_scope_says_so() {
    let src = "struct R {\n  n: Int\n}\nfn mk() -> R {\n  R { n: 1 }\n}\nfn main() {\n  with r = mk() {\n    print(r.n)\n  }\n}\n";
    let found = common::findings(src);
    assert!(found.iter().any(|f| f.0 == "E0471"), "{found:?}");
}

#[test]
fn a_trap_inside_the_block_ends_the_program_before_the_cleanup() {
    // As for `with value { }` (traps p05, p06): a trap ends the task or the program; the pending exits do not run.
    let src = "struct G {\n  n: Int\n}\nimpl Scope for G {\n  fn exit(mut self) !stdio {\n    print(\"exit\")\n  }\n}\nfn mk() -> G {\n  G { n: 1 }\n}\nfn main() !stdio {\n  with g = mk() {\n    let xs = [1]\n    print(xs[g.n + 4])\n  }\n}\n";
    assert!(common::interp(src).is_err());
}

#[test]
fn an_unknown_name_is_not_replaced_by_a_module() {
    // `f` is one letter from `fs`, and a module is no value: no patch that changes the meaning.
    let src = "use std.fs\nfn main() !fs {\n  let x = f.name\n}\n";
    for d in common::check_json(src) {
        if d.get("code").and_then(|c| c.as_str()) == Some("E0200") {
            assert!(d.get("fix").map_or(true, |f| f.as_array().map_or(true, |a| a.is_empty())), "{}", d.to_json());
        }
    }
}

#[test]
fn the_effects_of_the_cleanup_belong_to_the_caller() {
    // `exit` prints, so the function with the block performs `stdio` even if its body does not.
    let src = "struct G {\n  n: Int\n}\nimpl Scope for G {\n  fn exit(mut self) !stdio {\n    print(\"x\")\n  }\n}\nfn mk() -> G {\n  G { n: 1 }\n}\nfn quiet() {\n  with g = mk() {\n    let _n = g.n\n  }\n}\nfn main() {\n  quiet()\n}\n";
    let dir = common::scratch("with-named-effects");
    std::fs::write(dir.join("p.sq"), src).unwrap();
    let o = common::siq_in(&dir, &["check", "p.sq", "--effects"]);
    assert_eq!(o.stdout.trim(), "main: stdio", "{}{}", o.stdout, o.stderr);
}
