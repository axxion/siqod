//! 6.8c: what a program may trust. A `Str` is always UTF-8 (a file, standard input, a connection and the command line give
//! text only when it is, else an error or Latin-1); an expression whose type nothing decides is an error (E0489), not a
//! program that happens to run; and input nested 20,000 levels deep is a diagnostic (E0114), not a stack overflow.

mod common;

use common::{build_codes, build_exe, codes, interp_named, interp_stdin, run_exe, run_exe_stdin, siq_in};

/// Writes bytes that are not UTF-8 to a file and reads them back as text and as bytes.
const NOT_UTF8: &str = r#"use std.fs
fn main() !fs {
    let path = arg(0)
    let _w = fs.write_bytes(path, Bytes.of([104, 255, 254, 105, 0, 200]))
    match fs.read_text(path) {
        ok(t) => print("text {t.len()}")
        err(fs.Err.NotUtf8(p)) => print("not utf8: {p == path}")
        err(_) => print("another error")
    }
    match fs.read_bytes(path) {
        ok(b) => print("bytes {b.len()} {b[1]} {b[5]}")
        err(_) => print("no bytes")
    }
    let _w2 = fs.write_text(path, "h\u{e9}llo")
    match fs.read_text(path) {
        ok(t) => print("text {t.len()} {t}")
        err(_) => print("err")
    }
    let _r = fs.remove(path)
}
"#;

const WANT: &str = "not utf8: true\nbytes 6 255 200\ntext 5 héllo\n";

#[test]
fn a_file_that_is_not_utf8_is_an_error_not_a_str() {
    let path = common::scratch("trust-file").join("data.bin");
    let p = path.to_string_lossy().to_string();
    // the interpreter, optimized or not
    for flags in [&[][..], &["--no-opt"][..]] {
        let got = interp_named("t.sq", NOT_UTF8, &[p.as_str()], flags).unwrap();
        assert_eq!(got, WANT, "interpreter {flags:?}");
    }
    // natively
    let exe = build_exe("trust_file", NOT_UTF8, &[]).unwrap();
    let o = run_exe(&exe, &[p.as_str()]);
    assert_eq!(String::from_utf8_lossy(&o.stdout).replace("\r\n", "\n"), WANT, "native");
}

#[test]
fn standard_input_that_is_not_utf8_is_read_as_latin_1() {
    let src = "fn main() {\n    let all = io.read_all()\n    print(\"{all.len()} {all.to_bytes().len()}\")\n}\n";
    // 0xff alone is not UTF-8: it is U+00FF (two bytes as UTF-8)
    let o = interp_stdin("t.sq", src, &[0xff, b'a']);
    assert_eq!((o.status, o.stdout.as_str()), (0, "2 3\n"), "{}", o.stderr);
    let exe = build_exe("trust_stdin", src, &[]).unwrap();
    let o = run_exe_stdin(&exe, &[], &[0xff, b'a']);
    assert_eq!((o.status, o.stdout.as_str()), (0, "2 3\n"), "{}", o.stderr);
}

#[test]
fn what_a_connection_sends_is_text_whatever_the_bytes() {
    let src = r#"use std.net
use std.task
fn serve(l: net.Listener) -> Res[(), net.Err] !net {
    let c = l.accept()?
    c.write_bytes(Bytes.of([104, 255, 105, 195, 169]))?
    c.close()
    ok(())
}
fn main() -> Res[(), net.Err] {
    let l = net.listen("127.0.0.1", 0)?
    let port = l.port()
    task.scope(|s| {
        let h = s.spawn(|| serve(l))
        let c = net.connect("127.0.0.1", port)?
        let t = match c.read_all() {
          ok(_) => "taken as text"
          err(net.Err.NotUtf8) => net.latin1(c.read_bytes()?)
          err(e) => "{e}"
        }
        print("{t.len()} {t.to_bytes().len()}")
        let _r = h.join()
        ok(())
    })
}
"#;
    // h, U+00FF, i, U+00C3, U+00A9 when read as Latin-1: not UTF-8 as sent (0xff), so `read_all` answers NotUtf8 and takes nothing
    assert_eq!(interp_named("t.sq", src, &[], &[]).unwrap(), "5 8\n");
    let exe = build_exe("trust_net", src, &[]).unwrap();
    let o = run_exe(&exe, &[]);
    assert_eq!(String::from_utf8_lossy(&o.stdout).replace("\r\n", "\n"), "5 8\n", "{}", String::from_utf8_lossy(&o.stderr));
}

#[cfg(unix)]
#[test]
fn a_command_line_argument_that_is_not_utf8_is_latin_1() {
    use std::os::unix::ffi::OsStrExt;
    let src = "fn main() {\n    let a = arg(0)\n    print(\"{a.len()} {a.to_bytes().len()}\")\n}\n";
    let exe = build_exe("trust_args", src, &[]).unwrap();
    let o = std::process::Command::new(&exe).arg(std::ffi::OsStr::from_bytes(&[0xff, b'x'])).output().unwrap();
    assert_eq!(String::from_utf8_lossy(&o.stdout), "2 3\n");
}

#[test]
fn an_expression_whose_type_nothing_decides_is_an_error() {
    // `build --no-opt` used to stop with "type ?N needs the memory model"; `run` and an optimized build went on.
    let none = "fn main() {\n    print(none.is_some())\n}\n";
    assert_eq!(codes(none), vec!["E0489"]);
    assert_eq!(build_codes(none).first().map(|s| s.as_str()), Some("E0489"));
    let closure = "fn main() {\n    let f = |x| 5\n}\n";
    assert!(codes(closure).contains(&"E0489".to_string()), "{:?}", codes(closure));
    // the use decides the type: these are fine
    let ok = "fn main() {\n    var xs = []\n    xs.push(1)\n    let g = |y| y + 1\n    let n: Opt[Int] = none\n    print(\"{xs.len()} {g(2)} {n.is_none()}\")\n}\n";
    assert_eq!(codes(ok), Vec::<String>::new());
    assert_eq!(interp_named("t.sq", ok, &[], &["--no-opt"]).unwrap(), "1 3 true\n");
}

/// The programs of 20,000 levels: each says what it nests.
fn deep_programs(n: usize) -> Vec<(&'static str, String)> {
    let rep = |s: &str, k: usize| s.repeat(k);
    vec![
        ("parens", format!("fn main(){{\nlet x={}1{}\n}}\n", rep("(", n), rep(")", n))),
        ("brackets", format!("fn main(){{\nlet x={}{}\n}}\n", rep("[", n), rep("]", n))),
        ("blocks", format!("fn main(){{\n{}{}\n}}\n", rep("{", n), rep("}", n))),
        ("ifs", format!("fn main(){{\n{}1{}\n}}\n", rep("if true{", n), rep("}else{2}", n))),
        ("closures", format!("fn main(){{\nlet f={}1\n}}\n", rep("|x| ", n))),
        ("negs", format!("fn main(){{\nlet x={}1\n}}\n", rep("-", n))),
        ("sum", format!("fn main(){{\nlet x=1{}\n}}\n", rep("+1", n))),
        ("calls", format!("fn main(){{\nlet x=f{}\n}}\n", rep("(f", n) + &rep(")", n))),
        ("methods", format!("fn main(){{\nlet x=a{}\n}}\n", rep(".b()", n))),
        ("interpolations", format!("fn main(){{\nlet x={}x{}\n}}\n", rep("\"{", n), rep("}\"", n))),
        ("generics", format!("fn f(x:{}Int{}){{\n}}\n", rep("List[", n), rep("]", n))),
        ("patterns", format!("fn main(){{\nmatch 1{{\n{}1{}=>1\n_=>2\n}}\n}}\n", rep("(", n), rep(")", n))),
    ]
}

#[test]
fn nesting_of_20000_levels_is_a_diagnostic() {
    let dir = common::scratch("trust-deep");
    for (name, src) in deep_programs(20_000) {
        let file = format!("{name}.sq");
        std::fs::write(dir.join(&file), src).unwrap();
        for args in [vec!["check", "--brief", file.as_str()], vec!["fmt", "--check", file.as_str()], vec!["build", file.as_str(), "-o", "out.exe"], vec!["run", file.as_str()]] {
            let o = siq_in(&dir, &args);
            assert!(o.status == 1 || o.status == 2, "{name}: `siq {}` ended with status {}:\n{}", args.join(" "), o.status, o.stderr.chars().take(400).collect::<String>());
        }
        let o = siq_in(&dir, &["check", "--brief", &file]);
        assert!(o.stdout.contains("E0114") || o.stderr.contains("E0114"), "{name}: no E0114:\n{}{}", o.stdout, o.stderr.chars().take(400).collect::<String>());
    }
}

#[test]
fn nesting_below_the_limit_compiles_and_runs() {
    // 450 parentheses, 450 blocks, 450 `if`s, a sum of 1,400 terms and a chain of 700 calls: all within the limit, on every backend
    let rep = |s: &str, k: usize| s.repeat(k);
    let src = format!(
        "fn main() {{\n    let a = {}1{}\n    let b = {}2{}\n    let c = 1{}\n    let d = {}3{}\n    let e = \"x\"{}.len()\n    print(\"{{a}} {{b}} {{c}} {{d}} {{e}}\")\n}}\n",
        rep("(", 450),
        rep(")", 450),
        rep("if true {", 450),
        rep("} else { 0 }", 450),
        rep(" + 1", 1400),
        rep("{", 450),
        rep("}", 450),
        rep(".repeat(1)", 700)
    );
    assert_eq!(codes(&src), Vec::<String>::new());
    let want = "1 2 1401 3 1\n";
    assert_eq!(interp_named("t.sq", &src, &[], &[]).unwrap(), want);
    let exe = build_exe("trust_deep_ok", &src, &[]).unwrap();
    assert_eq!(String::from_utf8_lossy(&run_exe(&exe, &[]).stdout).replace("\r\n", "\n"), want);
}
