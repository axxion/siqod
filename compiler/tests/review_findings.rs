//! What the last review before 0.1.0 found, one test for each: a crash and an exponential walk of the checker, a patch of `siq fix` that
//! broke callers, a patch that glued two words together, `siq mcp` started by its full path, and five smaller ones.

#![cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]

mod common;

use std::path::Path;
use std::process::Command;
use std::time::Instant;

fn checked(src: &str) -> common::Out {
    let dir = common::program("t.sq", src);
    common::siq_in(&dir, &["check", "t.sq"])
}

#[test]
fn a_cycle_of_supertraits_is_a_diagnostic() {
    for src in [
        "trait A: A {}\nfn f[T: A](x: T) { x.m() }\n",
        "trait A: B {}\ntrait B: A {}\nfn f[T: A](x: T) { x.m() }\n",
        "trait A: B {}\ntrait B: C {}\ntrait C: A {}\nstruct X {}\nimpl A for X {}\nfn main() { let _d = X {}.to[dyn A]() }\n",
    ] {
        let o = checked(src);
        assert_eq!(o.status, 1, "{src}{}{}", o.stdout, o.stderr);
        let all = format!("{}{}", o.stdout, o.stderr);
        assert!(all.contains("E0304") && all.contains("its own supertrait"), "{src}{all}");
    }
}

#[test]
fn a_type_held_twice_at_every_level_is_walked_once() {
    let mut types = String::from("struct S0 { a: Int }\n");
    for i in 1..=30 {
        types.push_str(&format!("struct S{i} {{ a: S{0}, b: S{0} }}\n", i - 1));
    }
    // (2^30 paths: a walk of the paths does not end within the limit of a test)
    for (body, ok) in [
        ("fn f(x: S30) { print(x) }\n", false),
        ("fn f(x: S30, y: S30) -> Bool { x == y }\n", false),
        ("use std.json\nfn f(x: S30) { print(json.encode(x)) }\n", true),
        ("fn g[T: Default](_x: T) {}\nfn f(x: S30) { g(x) }\n", false),
    ] {
        let start = Instant::now();
        let o = checked(&format!("{types}{body}"));
        assert_eq!(o.status == 0, ok, "{body}{}{}", o.stdout, o.stderr);
        assert!(start.elapsed().as_secs() < 60, "{body}: {:?}", start.elapsed());
    }
    let dir = common::program("t.sq", &format!("{types}fn f(x: S30) {{ print(x) }}\n"));
    let start = Instant::now();
    let o = common::siq_in(&dir, &["build", "t.sq"]);
    assert_eq!(o.status, 1, "{}{}", o.stdout, o.stderr);
    assert!(start.elapsed().as_secs() < 60, "{:?}", start.elapsed());
}

#[test]
fn fix_does_not_change_the_signature_of_a_function_unasked() {
    let src = "pub fn inc(n:Int)->Int{\nn=n+1\nn\n}\nprint(\"{inc(1)}\")\n";
    let dir = common::program("t.sq", src);
    let o = common::siq_in(&dir, &["fix", "t.sq"]);
    assert_eq!(std::fs::read_to_string(dir.join("t.sq")).unwrap().replace("\r\n", "\n"), src, "{}{}", o.stdout, o.stderr);
    let j = common::siq_in(&dir, &["check", "--json", "t.sq"]);
    assert!(j.stdout.contains("\"safe\":false") && j.stdout.contains("\"applicability\":\"guess\""), "{}", j.stdout);
    // A method of a trait is one signature too; a private function is repaired with its calls, as before.
    let dir = common::program("t.sq", "trait T{\nfn f(self,n:Int){\nn+=1\nprint(n)\n}\n}\nfn main(){}\n");
    let o = common::siq_in(&dir, &["check", "--json", "t.sq"]);
    assert!(o.stdout.contains("\"safe\":false"), "{}", o.stdout);
    let dir = common::program("t.sq", "fn bump(n:Int){\nn+=1\nprint(n)\n}\nvar x=1\nbump(x)\n");
    let o = common::siq_in(&dir, &["fix", "t.sq"]);
    let text = std::fs::read_to_string(dir.join("t.sq")).unwrap();
    assert!(text.contains("fn bump(mut n:Int)") && text.contains("bump(mut x)"), "{text}{}{}", o.stdout, o.stderr);
}

#[test]
fn a_chain_of_comparisons_without_spaces_is_fixed() {
    let dir = common::program("t.sq", "let z=1<2<3\nprint(\"{z}\")\n");
    let o = common::siq_in(&dir, &["fix", "t.sq"]);
    assert_eq!(std::fs::read_to_string(dir.join("t.sq")).unwrap().replace("\r\n", "\n"), "let z=1<2 and 2<3\nprint(\"{z}\")\n", "{}{}", o.stdout, o.stderr);
}

/// The reply of `siq mcp ARGS`, started by its full path with no `siq` on `PATH`, to one call of `tool` on `t.sq`.
fn mcp_call(dir: &Path, args: &[&str], tool: &str) -> String {
    let exe = common::siq().to_string_lossy().trim_start_matches("\\\\?\\").to_string();
    let mut cmd = Command::new(exe);
    let path = if cfg!(windows) { format!("{}\\System32", std::env::var("SystemRoot").unwrap()) } else { "/usr/bin:/bin".to_string() };
    cmd.current_dir(dir).arg("mcp").args(args).env("PATH", path).env_remove("SIQ_EXE").env_remove("SIQ_EFFECT_CEILING").env("SIQ_CACHE_DIR", common::cache_dir());
    let call = format!("{{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"tools/call\",\"params\":{{\"name\":\"{tool}\",\"arguments\":{{\"path\":\"t.sq\"}}}}}}\n");
    let o = common::output_within_input(&mut cmd, Some(call.as_bytes())).unwrap();
    String::from_utf8_lossy(&o.stdout).to_string()
}

#[test]
fn the_mcp_server_starts_its_tools_with_its_own_executable() {
    let dir = common::program("t.sq", "print(\"{6*7}\")\n");
    for tool in ["check", "run", "test", "fmt", "build"] {
        let r = mcp_call(&dir, &[], tool);
        assert!(r.contains("\"isError\":false") && !r.contains("cannot start"), "{tool}: {r}");
    }
    for tool in ["check", "run", "test", "fmt", "build"] {
        let r = mcp_call(&dir, &["--exe", "no_such_siq"], tool);
        assert!(r.contains("\"isError\":true") && r.contains("cannot start"), "{tool}: {r}");
        assert_eq!(r.matches("cannot start").count(), 1, "{tool}: {r}");
    }
}

fn package(files: &[(&str, &str)]) -> std::path::PathBuf {
    let dir = common::scratch("review-package");
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(dir.join("siq.toml"), "[package]\nname = \"pk\"\nversion = \"0.1.0\"\nedition = \"2027\"\n").unwrap();
    for (name, text) in files {
        std::fs::write(dir.join("src").join(name), text).unwrap();
    }
    dir
}

#[test]
fn a_module_named_like_a_called_prelude_function_is_the_programs_error() {
    let dir = package(&[("args.sq", "pub fn hello()->Str{\n\"ok\"\n}\n"), ("main.sq", "use pkg.args\nfn main(){\nlet _=args()\nprint(args.hello())\n}\n")]);
    let o = common::siq_in(&dir, &["check"]);
    let all = format!("{}{}", o.stdout, o.stderr);
    assert!(o.status == 1 && all.contains("E0201") && !all.contains("E0217"), "{all}");
    // (a module of that name whose prelude namesake is not called is as it was)
    std::fs::write(dir.join("src/main.sq"), "use pkg.args\nfn main(){\nprint(args.hello())\n}\n").unwrap();
    let o = common::siq_in(&dir, &["check"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
}

#[test]
fn a_generic_struct_of_another_module_takes_its_type_arguments() {
    let dir = package(&[
        ("m.sq", "pub struct Boxed[T]{\npub val:T\n}\n"),
        ("main.sq", "use pkg.m\nfn wrap[T](x:T)->m.Boxed[T]{\nm.Boxed[T]{val:x}\n}\nfn main(){\nlet a=m.Boxed[Int]{val:2}\nlet b=wrap(3)\nprint(\"{a.val} {b.val}\")\n}\n"),
    ]);
    let o = common::siq_in(&dir, &["run"]);
    assert_eq!((o.status, o.stdout.as_str()), (0, "2 3\n"), "{}", o.stderr);
}

#[test]
fn build_without_an_argument_finds_the_package_above() {
    let dir = package(&[("main.sq", "fn main(){\nprint(\"hi\")\n}\n")]);
    let o = common::siq_in(&dir.join("src"), &["build"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    let empty = common::scratch("review-empty");
    let o = common::siq_in(&empty, &["build"]);
    // (a scratch directory has no package above it)
    assert!(o.status == 1 && o.stderr.contains("no `siq.toml` in this directory or above"), "{}{}", o.stdout, o.stderr);
}

#[test]
fn the_fix_for_a_missing_dyn_conversion_writes_the_trait_as_the_file_does() {
    let dir = package(&[
        ("m.sq", "pub trait T{\nfn v(self)->Int\n}\npub struct S{\npub x:Int\n}\nimpl T for S{\nfn v(self)->Int{\nself.x\n}\n}\n"),
        ("main.sq", "use pkg.m\nfn main(){\nlet xs:List[dyn m.T]=[m.S{x:1}]\nprint(xs[0].v())\n}\n"),
    ]);
    let o = common::siq_in(&dir, &["fix", "src/main.sq"]);
    let o2 = common::siq_in(&dir, &["run"]);
    assert_eq!((o2.status, o2.stdout.as_str()), (0, "1\n"), "{}{}{}", o.stdout, o.stderr, o2.stderr);
}

#[test]
fn check_keeps_to_max_and_offset_in_its_default_output() {
    let dir = common::program("t.sq", "let a = unknown_1\nlet b = unknown_2\nlet c = unknown_3\nprint(\"{a} {b} {c}\")\n");
    let o = common::siq_in(&dir, &["check", "--max", "1", "--offset", "1", "t.sq"]);
    let all = format!("{}{}", o.stdout, o.stderr);
    assert!(o.status == 1 && all.matches("error[E0200]").count() == 1 && all.contains("unknown name `unknown_2`") && all.contains("... 1 more (offset 2)"), "{all}");
    let o = common::siq_in(&dir, &["check", "--max-chars", "1", "t.sq"]);
    let all = format!("{}{}", o.stdout, o.stderr);
    assert!(all.matches("error[E0200]").count() == 1 && all.contains("... 2 more (offset 1)"), "{all}");
    // At or past the end there is nothing to show, and the errors still decide the status.
    let o = common::siq_in(&dir, &["check", "--offset", "9", "t.sq"]);
    let all = format!("{}{}", o.stdout, o.stderr);
    assert!(o.status == 1 && !all.contains("error[") && all.contains("... 0 more (offset 3)"), "{all}");
}

#[test]
fn a_brief_finding_is_one_line() {
    let dir = common::program("t.sq", "let a = 1; let b = 2\nprint(\"{a} {b}\")\n");
    let o = common::siq_in(&dir, &["check", "--brief", "t.sq"]);
    let all = format!("{}{}", o.stdout, o.stderr);
    let lines: Vec<&str> = all.lines().collect();
    assert!(lines.len() == 2 && lines[0].contains("W0030") && lines[0].contains("\\n") && lines[1] == "ok", "{all}");
}

#[test]
fn a_match_with_no_arms_is_reported_where_it_stands() {
    let o = checked("enum E {\n    A\n    B\n}\nlet e = E.A\nlet x = match e {\n}\nprint(\"{x}\")\n");
    let all = format!("{}{}", o.stdout, o.stderr);
    assert!(all.contains("E0430") && all.contains("t.sq:6:9"), "{all}");
}

#[test]
fn the_holes_of_a_match_fix_name_the_type_of_the_arms() {
    let dir = common::program("t.sq", "enum C {\n    R\n    G\n}\nlet c = C.R\nlet s = match c {\n    R => \"r\"\n}\nprint(s)\n");
    let o = common::siq_in(&dir, &["check", "--json", "t.sq"]);
    assert!(o.stdout.contains("\"name\":\"G\",\"ty\":\"Str\""), "{}", o.stdout);
}

#[test]
fn bind_reads_a_header_that_starts_with_a_byte_order_mark() {
    let dir = common::program("t.h", "\u{feff}int c_add(int a, int b);\n");
    let o = common::siq_in(&dir, &["bind", "t.h", "-o", "t.sq"]);
    let text = std::fs::read_to_string(dir.join("t.sq")).unwrap();
    assert!(o.status == 0 && text.contains("pub fn c_add(") && !text.contains("skipped:"), "{text}{}{}", o.stdout, o.stderr);
}

#[test]
fn help_lists_the_root_and_the_token_of_mcp() {
    let dir = common::program("t.sq", "");
    let o = common::siq_in(&dir, &["mcp", "--help"]);
    assert!(o.stdout.contains("[--root DIR]") && o.stdout.contains("[--token TOKEN]"), "{}{}", o.stdout, o.stderr);
}

#[test]
fn one_request_over_the_memory_there_is_has_the_programs_trace_in_the_interpreter() {
    for src in [
        "print(\"a\".repeat(1000000000000).len())\n",
        "print(\"a\".pad_left(1000000000000).len())\n",
        "let b: Buf[U8] = Buf.new(100000000000)\nprint(b.len())\n",
    ] {
        let dir = common::program("t.sq", src);
        let o = common::siq_in(&dir, &["run", "t.sq"]);
        assert!(o.status == 101 && o.stderr.contains("out of memory") && o.stderr.contains("t.sq:1") && !o.stderr.contains("interp.sq"), "{src}{}{}", o.stdout, o.stderr);
    }
}

#[test]
fn a_match_on_a_type_not_known_yet_shows_no_inference_variable() {
    let o = checked("let o = none\nmatch o {\n    some(x) => print(x)\n}\n");
    let all = format!("{}{}", o.stdout, o.stderr);
    assert!(all.contains("E0430") && all.contains("`Opt[_]`") && !all.contains("Opt[?"), "{all}");
}
