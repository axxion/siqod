//! Input that nests, or runs on, without end (7.23): a file of 100,000 levels of anything gets ONE diagnostic (E0114) that names
//! the first level past the limit, not one error for each level that is still open, and no diagnostic quotes more of a line
//! than a few hundred bytes, so a file of one line of 10 MB cannot make output of gigabytes. Found by an independent red-team
//! pass (a file of 36,000 parentheses made `siq check` print 2 GB and then run out of memory). Also here: the nesting of loops
//! cost twice as much for each level (the ownership pass walked the body of a loop twice, and that body held a loop).

mod common;

use common::{Out, TIMED_OUT, run_limited, scratch, siq};
use std::path::Path;
use std::process::Command;

/// `siq ARGS` in `dir`, killed after `secs`.
fn run_in(dir: &Path, args: &[&str], secs: u64) -> Out {
    let mut c = Command::new(siq());
    c.current_dir(dir).args(args);
    run_limited(c, secs)
}

/// The programs of `n` levels: each says what it nests. `n` is far past the limit (about 500 levels of brackets, 1,500 terms).
fn deep_programs(n: usize) -> Vec<(&'static str, String)> {
    let rep = |s: &str, k: usize| s.repeat(k);
    vec![
        ("parens", format!("fn main(){{\nprint({}1{})\n}}\n", rep("(", n), rep(")", n))),
        ("parens_lines", format!("fn main(){{\nprint(\n{}1\n{})\n}}\n", rep("(\n", n), rep(")\n", n))),
        ("brackets", format!("fn main(){{\nlet x={}1{}\n}}\n", rep("[", n), rep("]", n))),
        ("tuples", format!("fn main(){{\nlet x={}1,2{}\n}}\n", rep("(", n), rep(",2)", n))),
        ("blocks", format!("fn main(){{\n{}print(1)\n{}}}\n", rep("{\n", n), rep("}\n", n))),
        ("ifs", format!("fn main(){{\n{}print(1)\n{}}}\n", rep("if true{\n", n), rep("}\n", n))),
        ("else_ifs", format!("fn main(){{\nlet x=1\n{}{{\nprint(1)\n}}\n}}\n", rep("if x==0{\nprint(0)\n}else ", n))),
        ("matches", format!("fn main(){{\nlet x=1\n{}print(1)\n{}}}\n", rep("match x{\n_=>", n), rep("}\n", n))),
        ("match_values", format!("fn main(){{\nlet x=1\nlet y={}1{}\nprint(y)\n}}\n", rep("match x{_=>", n), rep("}", n))),
        ("whiles", format!("fn main(){{\nvar i=0\n{}i+=1\n{}}}\n", rep("while i<1{\n", n), rep("}\n", n))),
        ("fors", format!("fn main(){{\n{}print(1)\n{}}}\n", rep("for i in 0..1{\n", n), rep("}\n", n))),
        ("closures", format!("fn main(){{\nlet f={}1\n}}\n", rep("|x| ", n))),
        ("closure_blocks", format!("fn main(){{\nlet f={}1{}\n}}\n", rep("|x|{ ", n), rep("}", n))),
        ("negs", format!("fn main(){{\nprint({}1)\n}}\n", rep("-", n))),
        ("bit_nots", format!("fn main(){{\nprint({}1)\n}}\n", rep("~", n))),
        ("sum", format!("fn main(){{\nprint(1{})\n}}\n", rep("+1", n))),
        ("and_chain", format!("fn main(){{\nprint(true{})\n}}\n", rep(" and true", n))),
        ("calls", format!("fn f(a:Int)->Int{{a}}\nfn main(){{\nprint({}1{})\n}}\n", rep("f(", n), rep(")", n))),
        ("methods", format!("fn main(){{\nprint(1{})\n}}\n", rep(".abs()", n))),
        ("indexes", format!("fn main(){{\nlet a=[0]\nprint(a{}[0]{})\n}}\n", rep("[a", n), rep("]", n))),
        ("interpolations", format!("fn main(){{\nprint({}1{})\n}}\n", rep("\"{", n), rep("}\"", n))),
        ("struct_literals", format!("struct S{{a:Int}}\nfn main(){{\nlet s={}1{}\n}}\n", rep("S{a:", n), rep("}", n))),
        ("list_types", format!("fn main(){{\nlet x:{}Int{}=[]\n}}\n", rep("List[", n), rep("]", n))),
        ("fn_types", format!("fn main(){{\nlet x:{}Int=|a|a\n}}\n", rep("|Int|->", n))),
        ("tuple_types", format!("fn main(){{\nlet x:{}Int,Int{}\n}}\n", rep("(", n), rep(")", n))),
        ("patterns", format!("fn main(){{\nmatch some(1){{\n{}a{}=>print(1)\n_=>print(2)\n}}\n}}\n", rep("some(", n), rep(")", n))),
        ("tuple_patterns", format!("fn main(){{\nmatch 1{{\n{}a,b{}=>print(1)\n}}\n}}\n", rep("(", n), rep(")", n))),
    ]
}

fn count(text: &str, what: &str) -> usize {
    text.matches(what).count()
}

#[test]
fn a_hundred_thousand_levels_make_one_short_diagnostic() {
    let dir = scratch("deep-100k");
    for (index, (name, src)) in deep_programs(100_000).into_iter().enumerate() {
        let file = format!("{name}.sq");
        std::fs::write(dir.join(&file), &src).unwrap();
        // Human, one line each and JSON: one E0114, nothing else, and the output is a few hundred bytes, not the size of the source.
        let human = run_in(&dir, &["check", &file], 60);
        assert_eq!(human.status, 1, "{name}: check: {}", human.stderr.chars().take(300).collect::<String>());
        let all = format!("{}{}", human.stdout, human.stderr);
        assert_eq!(count(&all, "E0114"), 1, "{name}: not one E0114:\n{}", all.chars().take(1500).collect::<String>());
        assert_eq!(count(&all, "error["), 1, "{name}: more than one error:\n{}", all.chars().take(1500).collect::<String>());
        assert!(all.len() < 3000, "{name}: {} bytes of output", all.len());
        assert!(all.lines().all(|l| l.len() < 400), "{name}: a line of the output is longer than 400 bytes");
        let brief = run_in(&dir, &["check", "--brief", &file], 60);
        let all = format!("{}{}", brief.stdout, brief.stderr);
        assert_eq!(all.lines().count(), 1, "{name}: brief:\n{}", all.chars().take(1500).collect::<String>());
        assert!(all.contains(" E0114 "), "{name}: {all}");
        let json = run_in(&dir, &["check", "--json", &file], 60);
        let all = format!("{}{}", json.stdout, json.stderr);
        assert!(all.contains("\"errors\":1,") && count(&all, "\"code\"") == 1, "{name}: json:\n{}", all.chars().take(1500).collect::<String>());
        assert!(all.len() < 3000, "{name}: {} bytes of JSON", all.len());
        // The other commands stop at the same place, with the same one diagnostic or a pointer to `check`.
        let mut others = vec![vec!["fmt", "--check", file.as_str()], vec!["run", file.as_str()], vec!["build", file.as_str(), "-o", "out.exe"]];
        if index % 5 == 0 {
            others.push(vec!["build", file.as_str(), "--target", "wasm", "-o", "out.wasm"]);
            others.push(vec!["sir", file.as_str()]);
        }
        for args in others {
            let o = run_in(&dir, &args, 60);
            let all = format!("{}{}", o.stdout, o.stderr);
            assert!(o.status == 1 || o.status == 2, "{name}: `siq {}` ended with status {}:\n{}", args.join(" "), o.status, all.chars().take(400).collect::<String>());
            assert!(all.len() < 3000, "{name}: `siq {}`: {} bytes of output", args.join(" "), all.len());
            assert!(count(&all, "E0114") <= 1 && !all.contains("stack overflow") && !all.contains("out of memory"), "{name}: `siq {}`:\n{}", args.join(" "), all.chars().take(400).collect::<String>());
        }
    }
}

#[test]
fn the_too_deep_error_names_the_first_level_and_nothing_follows() {
    // 600 levels: the limit is about 500, so the error is where the level 500 or so opens, on a line that is cut for the quote.
    let dir = scratch("deep-first");
    let src = format!("fn main(){{\nprint({}1{})\n}}\n", "(".repeat(600), ")".repeat(600));
    std::fs::write(dir.join("p.sq"), src).unwrap();
    let o = run_in(&dir, &["check", "p.sq"], 30);
    let first = o.stderr.lines().chain(o.stdout.lines()).find(|l| l.contains("-->")).unwrap().to_string();
    let col: usize = first.rsplit(':').next().unwrap().trim().parse().unwrap();
    assert!((495..=520).contains(&col), "the error is at column {col}: {first}");
    let marks: Vec<&str> = o.stderr.lines().chain(o.stdout.lines()).filter(|l| l.starts_with("   | ") && l.contains('^')).collect();
    assert_eq!(marks.len(), 1);
    assert_eq!(marks[0].matches('^').count(), 1, "the marker is the one bracket: {}", marks[0]);
}

#[test]
fn a_line_of_a_megabyte_is_quoted_in_a_window() {
    // One line of 2 MB with an error every few bytes: every quote is cut (200 bytes and `...`), the marker stays under the start of the span.
    let dir = scratch("deep-line");
    let src = format!("fn main(){{\nlet x=1 {}\n}}\n", "+ ".repeat(1_000_000));
    std::fs::write(dir.join("l.sq"), src).unwrap();
    let o = run_in(&dir, &["check", "l.sq"], 120);
    assert_eq!(o.status, 1);
    let all = format!("{}{}", o.stdout, o.stderr);
    assert!(all.len() < 3_000_000, "{} bytes of output", all.len());
    assert!(all.lines().all(|l| l.len() < 400), "a line of the output is longer than 400 bytes");
    assert!(all.contains("..."), "the quote shows that it is cut");
    let brief = run_in(&dir, &["check", "--brief", "l.sq"], 120);
    assert!(brief.stdout.len() + brief.stderr.len() < 1_000_000);
    // A long line of non-ASCII text: the window starts and ends on a character, whatever the bytes.
    let src = format!("fn main(){{\nlet {} = )\n}}\n", "é".repeat(500));
    std::fs::write(dir.join("u.sq"), src).unwrap();
    let o = run_in(&dir, &["check", "u.sq"], 30);
    let all = format!("{}{}", o.stdout, o.stderr);
    assert!(all.contains("error[") && !all.contains('\u{fffd}'), "{all}");
    assert!(all.lines().all(|l| l.chars().count() < 400), "a line of the output is longer than 400 characters");
}

#[test]
fn loops_inside_loops_take_time_in_proportion_to_their_number() {
    // The ownership pass walked the body of a loop twice and the body held a loop: 2^depth walks. 25 levels took 8 s, 40 hung.
    let dir = scratch("deep-loops");
    for (name, open, mid, close) in [("while", "while i<1{\n", "i+=1\n", "}\n"), ("for", "for j in 0..1{\n", "i+=1\n", "}\n"), ("loop", "loop{\n", "i+=1\nbreak\n", "}\n")] {
        // 90 loops inside each other are under the limit (about 100), 400 are over it.
        for n in [60usize, 90, 400] {
            let src = format!("fn main(){{\nvar i=0\n{}{}{}}}\n", open.repeat(n), mid, close.repeat(n));
            let file = format!("{name}{n}.sq");
            std::fs::write(dir.join(&file), src).unwrap();
            let o = run_in(&dir, &["check", "--brief", &file], 60);
            assert_ne!(o.status, TIMED_OUT, "{name} {n}: no answer in 60 s");
            assert!(o.status == 0 || (n == 400 && o.status == 1 && o.stderr.contains("E0114")), "{name} {n}: status {}: {}{}", o.status, o.stdout, o.stderr);
            if name == "while" && n == 60 {
                let o = run_in(&dir, &["run", &file], 60);
                assert_eq!(o.status, 0, "{}", o.stderr);
            }
        }
    }
    // A value moved in an inner loop is still found, on the second walk of the outer one.
    let src = "fn eat(own v:List[Int])->Int{\nv.len()\n}\nfn main(){\nlet xs=[1]\nvar i=0\nwhile i<2{\nwhile i<3{\nlet n=eat(own xs)\ni+=n\n}\ni+=1\n}\n}\n";
    std::fs::write(dir.join("moved.sq"), src).unwrap();
    let o = run_in(&dir, &["check", "--brief", "moved.sq"], 30);
    assert!(o.stdout.contains("E0450") || o.stderr.contains("E0450"), "{}{}", o.stdout, o.stderr);
}

#[test]
fn polymorphic_recursion_is_refused_not_unrolled() {
    // `f[List[T]]` inside `f[T]` would be an endless chain of instances: the checker or the code generator must stop it.
    let dir = scratch("deep-poly");
    std::fs::write(dir.join("p.sq"), "fn f[T](n:Int,x:T){\nif n>0{\nf[List[T]](n-1,[x])\n}\n}\nfn main(){\nf(5,1)\n}\n").unwrap();
    for args in [vec!["build", "p.sq", "-o", "p.exe"], vec!["build", "p.sq", "--target", "wasm", "-o", "p.wasm"]] {
        let o = run_in(&dir, &args, 60);
        assert_ne!(o.status, TIMED_OUT, "`siq {}`: no answer in 60 s", args.join(" "));
        assert!(o.status == 1 || o.status == 2 || o.status == 0, "`siq {}`: status {}", args.join(" "), o.status);
        assert!(o.stdout.len() + o.stderr.len() < 5000);
    }
}

/// Types that double at every line: 40 lines would be 2^40 parts. One error at the line that passes the limit, in no time, whatever the tool.
#[test]
fn a_type_that_doubles_at_every_line_is_one_error() {
    let chain = |first: &str, line: &dyn Fn(usize) -> String| format!("{first}\n{}\n", (1..40).map(line).collect::<Vec<_>>().join("\n"));
    let programs = [
        ("lets", chain("let x0 = (1, 1)", &|k| format!("let x{k} = (x{}, x{})", k - 1, k - 1))),
        ("aliases", chain("type T0 = (Int, Int)", &|k| format!("type T{k} = (T{}, T{})", k - 1, k - 1))),
        ("generic_alias", format!("type D[T] = (T, T)\nfn f(_x: {}Int{}) {{\n}}\n", "D[".repeat(40), "]".repeat(40))),
        ("calls", chain("fn two[T](x: T) -> (T, T) {\n    (x, x)\n}\nlet x0 = two(1)", &|k| format!("let x{k} = two(x{})", k - 1))),
        ("closures", chain("let x0 = |a: Int| a", &|k| format!("let x{k} = (x{}, x{})", k - 1, k - 1))),
    ];
    let dir = scratch("deep-types");
    for (name, src) in programs {
        std::fs::write(dir.join("p.sq"), src + "print(1)\n").unwrap();
        for args in [vec!["check", "p.sq"], vec!["build", "p.sq", "-o", "p.exe"], vec!["run", "p.sq"]] {
            let o = run_in(&dir, &args, 60);
            let all = format!("{}{}", o.stdout, o.stderr);
            let head = all.chars().take(800).collect::<String>();
            assert_eq!(o.status, 1, "{name}: `siq {}`:\n{head}", args.join(" "));
            assert_eq!((count(&all, "error[E0114]"), count(&all, "error[")), (1, 1), "{name}: `siq {}`:\n{head}", args.join(" "));
        }
    }
    // Ten times is 2,047 parts, and fine.
    let small = format!("let x0 = (1, 1)\n{}\nlet (_, last) = x9\nlet ((_, b), _) = last\nlet (_, c) = b\nlet (_, d) = c\nlet (_, e) = d\nlet (_, f) = e\nlet (_, g) = f\nlet (_, h) = g\nprint(h == (1, 1))\n", (1..10).map(|k| format!("let x{k} = (x{}, x{})", k - 1, k - 1)).collect::<Vec<_>>().join("\n"));
    std::fs::write(dir.join("p.sq"), small).unwrap();
    let o = run_in(&dir, &["run", "p.sq"], 60);
    assert_eq!((o.status, o.stdout.trim()), (0, "true"), "{}", o.stderr);
}

/// A step of `comptime` can make a text of any size: the budget counts what is written, and what the program keeps has a limit of its own.
#[test]
fn a_comptime_text_without_end_is_an_error_and_not_the_end_of_the_compiler() {
    let dir = scratch("deep-comptime");
    let doubled = "fn f() -> Str {\n    var s = \"ab\"\n    for _ in 0..45 {\n        s = s + s\n    }\n    s\n}\nconst X = comptime f()\nprint(X.byte_len())\n";
    let many = "fn f() -> Int {\n    var l: List[Str] = []\n    let s = \"a\".repeat(1000000)\n    for i in 0..1000000 {\n        l.push(s + \"{i}\")\n    }\n    l.len()\n}\nconst X = comptime f()\nprint(X)\n";
    for (name, src) in [("repeat", "const X = comptime \"a\".repeat(1000000000)\nprint(X.byte_len())\n"), ("too_long", "const X = comptime \"a\".repeat(20000000)\nprint(X.byte_len())\n"), ("doubled", doubled), ("many", many)] {
        std::fs::write(dir.join("p.sq"), src).unwrap();
        for args in [vec!["build", "p.sq", "-o", "p.exe"], vec!["run", "p.sq"]] {
            let o = run_in(&dir, &args, 120);
            let all = format!("{}{}", o.stdout, o.stderr);
            assert!(o.status == 1 && count(&all, "error[E0444]") == 1, "{name}: `siq {}` ended with {}:\n{}", args.join(" "), o.status, all.chars().take(800).collect::<String>());
        }
    }
    std::fs::write(dir.join("p.sq"), "const X = comptime \"ab\".repeat(500000)\nprint(X.byte_len())\n").unwrap();
    let o = run_in(&dir, &["run", "p.sq"], 120);
    assert_eq!((o.status, o.stdout.trim()), (0, "1000000"), "{}", o.stderr);
}
