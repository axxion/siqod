//! Time that grows like the square of the input (6.3c2): the compiler is fed long inputs of the kinds a program writes
//! (a `match` of tens of thousands of arms, a block of tens of thousands of statements, a list of tens of thousands of
//! elements, a very long line, a long chain) and must answer within a bound. Each size is chosen so that the compiler
//! before the fix needed several times the bound and the compiler now needs a small part of it; the bounds are generous
//! (they guard against the growth, not against a slow machine) and are of processor time, which a loaded machine does not
//! stretch as it stretches the time on the clock. What was found, and what it was:
//!
//! * `fmt` parsed the file and printed the whole syntax tree (indented by depth) only to learn that the file parses;
//! * a diagnostic was rendered on a copy of the source whose table of line starts was built again for each one;
//! * two inference variables met in the unification always pointed the older to the newer, so the arms of a `match`
//!   or the elements of a list on a literal made a chain as long as the run, followed at each step;
//! * the arms of a `match` were each compared with all the arms before them (usefulness against the whole matrix);
//! * a column was counted from the start of its line, for each diagnostic;
//! * the resolver searched all the locals of a function for a name, the ownership pass searched all the locals
//!   declared so far at each use, the checker searched lists of expression offsets for each expression;
//! * the variants of an enum were compared by name for each arm, and for each other variant (a duplicate); the local of
//!   each unused binding was searched among all the locals; the fixes of a gathered finding were each compared with all
//!   the fixes before them;
//! * at every `if`, the pass that follows what is not `Send` joined all the locals of the function, with nothing to follow in almost all of them (9.807);
//! * at every arithmetic operator the checker asked every impl of the program for one that gives another type than its left operand (9.807).

mod common;

use common::{Out, TIMED_OUT, run_cpu_limited, scratch, siq};
use std::process::Command;

/// `siq ARGS FILE` on a file with the text `src`, killed after `secs` of processor time.
fn run(tag: &str, cmd: &[&str], src: &str, secs: u64) -> Out {
    let dir = scratch(tag);
    let file = dir.join("m.sq");
    std::fs::write(&file, src).unwrap();
    let mut c = Command::new(siq());
    c.args(cmd).arg(&file);
    run_cpu_limited(c, secs)
}

/// The compiler answered (0: fine, 1: diagnostics) in time.
fn answers(what: &str, o: &Out, secs: u64) {
    assert_ne!(o.status, TIMED_OUT, "{what}: no answer in {secs} s of processor time");
    assert!(o.status == 0 || o.status == 1, "{what}: status {}: {}", o.status, o.stderr.lines().rev().take(3).collect::<Vec<_>>().join(" | "));
}

/// The bound is on what the compiler computes: a program that waits longer than it passes, one that computes longer does not.
#[test]
fn the_bound_is_of_processor_time() {
    let run = |src: &str| {
        let dir = scratch("quad-bound");
        std::fs::write(dir.join("m.sq"), src).unwrap();
        let mut c = Command::new(siq());
        c.current_dir(&dir).args(["run", "m.sq"]);
        run_cpu_limited(c, 3)
    };
    let waits = run("use std.time\ntime.sleep(time.Duration.from_millis(4000))\nprint(1)\n");
    assert_eq!((waits.status, waits.stdout.as_str()), (0, "1\n"), "{}", waits.stderr);
    let computes = run("var x = 0\nwhile true {\n    x = x.wrap_add(1)\n}\n");
    assert_eq!(computes.status, TIMED_OUT, "{}{}", computes.stdout, computes.stderr);
}

#[test]
fn the_interpreter_joins_many_byte_parts_in_linear_time() {
    // 2 MiB from 4,096 parts, as a body read in pieces is. Each part was once added to a new copy of all before it.
    let src = "fn main() {\n    var one: List[Int] = []\n    for i in 0..512 {\n        one.push(i % 251)\n    }\n    let piece = Bytes.of(one)\n    var parts: List[Bytes] = []\n    for _i in 0..4096 {\n        parts.push(piece)\n    }\n    print(Bytes.join_all(parts).len())\n}\n";
    let o = run("quad-join", &["run"], src, 10);
    answers("many byte parts", &o, 10);
    assert_eq!((o.status, o.stdout.as_str()), (0, "2097152\n"), "{}", o.stderr);
}

#[test]
fn a_match_of_many_arms_takes_linear_time() {
    // Integer arms (the matrix has a row for each), alternatives (`a | b | c`), and a match on a literal, whose type is
    // a variable that every arm meets.
    let n = 40000;
    let ints: String = (0..n).map(|i| format!("{i}=>{i}\n")).collect();
    let src = format!("fn f(a:Int)->Int{{\nmatch a{{\n{ints}_=>0\n}}\n}}\n");
    answers("int arms", &run("quad-arms", &["check", "--brief"], &src, 10), 10);
    let ors: String = (0..n).map(|i| format!("{}|{}|{}=>{i}\n", 3 * i, 3 * i + 1, 3 * i + 2)).collect();
    let src = format!("fn f(a:Int)->Int{{\nmatch a{{\n{ors}_=>0\n}}\n}}\n");
    answers("alternative arms", &run("quad-ors", &["check", "--brief"], &src, 10), 10);
    let src = format!("fn main(){{\nmatch 1{{\n{}}}\n}}\n", "1=>1\n".repeat(n));
    let o = run("quad-lit", &["check", "--brief"], &src, 10);
    answers("arms on a literal", &o, 10);
    assert!(o.stderr.contains("E0430"), "a match without `_` is not exhaustive: {}", o.stderr);
}

#[test]
fn a_match_on_a_big_enum_takes_linear_time() {
    // Every variant has its arm: the exhaustiveness check asks, for each variant, which rows start with it.
    let n = 40000;
    let vs: String = (0..n).map(|i| format!("V{i}\n")).collect();
    let arms: String = (0..n).map(|i| format!("E.V{i}=>{i}\n")).collect();
    let src = format!("enum E{{\n{vs}}}\nfn f(e:E)->Int{{\nmatch e{{\n{arms}}}\n}}\n");
    answers("enum arms", &run("quad-enum", &["check", "--brief"], &src, 10), 10);
}

#[test]
fn a_long_block_takes_linear_time() {
    // Many statements; many bindings that nothing uses (a warning each, rendered); a late use of an early local.
    let n = 100000;
    let lets: String = (0..n).map(|i| format!("let a{i}={i}\n")).collect();
    let src = format!("fn main(){{\n{lets}}}\n");
    let o = run("quad-lets", &["check", "--brief"], &src, 10);
    answers("many unused bindings", &o, 10);
    assert!(o.stderr.lines().filter(|l| l.contains("W0001")).count() == n, "one warning for each binding");
    let n = 40000;
    let uses: String = "t=t+1\n".repeat(n);
    let src = format!("fn main(){{\nvar t=0\n{uses}print(t)\n}}\n");
    let o = run("quad-uses", &["check", "--brief"], &src, 10);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let closures: String = (0..n / 2).map(|i| format!("let f{i}=|x:Int| x+{i}\n")).collect();
    let src = format!("fn main(){{\n{closures}}}\n");
    answers("many closures", &run("quad-closures", &["check", "--brief"], &src, 10), 10);
}

#[test]
fn a_long_list_takes_linear_time() {
    let n = 60000;
    let items: Vec<String> = (0..n).map(|i| i.to_string()).collect();
    let src = format!("fn main(){{\nlet x=[{}]\nprint(x.len())\n}}\n", items.join(","));
    let o = run("quad-list", &["check", "--brief"], &src, 10);
    assert_eq!(o.status, 0, "{}", o.stderr);
}

#[test]
fn a_very_long_line_with_many_diagnostics_takes_linear_time() {
    // `|x||x|...` is `||` many times (`W0030`): one record with a patch for each, all on one line, and the column of each is counted from its start.
    let src = format!("fn main(){{\nlet f={}1\n}}\n", "|x|".repeat(100000));
    let o = run("quad-line", &["check", "--brief"], &src, 10);
    answers("one long line", &o, 10);
    assert!(o.stderr.matches("||=> or").count() > 1000, "a patch for each `||` expected");
}

#[test]
fn fmt_takes_linear_time() {
    // A long chain of `else if`, a long sum, nested blocks, and nesting up to the limit.
    let n = 6000;
    let chain: String = (1..n).map(|i| format!(" else if x=={i}{{\n}}")).collect();
    let src = format!("fn main(){{\nlet x=1\nif x==0{{\n}}{chain}\n}}\n");
    answers("else-if chain", &run("quad-fmt-else", &["fmt"], &src, 10), 10);
    let src = format!("fn main(){{\nlet x=1{}\n}}\n", "+1".repeat(1400));
    answers("sum", &run("quad-fmt-sum", &["fmt"], &src, 10), 10);
    let lets: String = (0..40000).map(|i| format!("let a{i}={i}\n")).collect();
    let src = format!("fn main(){{\n{lets}}}\n");
    answers("statements", &run("quad-fmt-lets", &["fmt"], &src, 10), 10);
    // Below the limit of nesting (E0114 stops the deeper ones): the tree of the file is not printed to learn that it parses.
    let src = format!("fn main(){{\n{}1{}\n}}\n", "if true{".repeat(440), "}else{2}".repeat(440));
    let o = run("quad-fmt-ifs", &["fmt"], &src, 10);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let src = format!("fn main(){{\nlet x=\"a\"{}\n}}\n", " + \"b\"".repeat(1400));
    answers("a long concatenation", &run("quad-fmt-cat", &["fmt"], &src, 10), 10);
}

#[test]
fn an_index_of_many_releases_is_read_in_linear_time() {
    // `siq add` reads the whole index, looks for a version listed twice and puts the releases in order.
    let n = 40000;
    let dir = scratch("quad-index");
    std::fs::create_dir_all(dir.join("reg/index/ti")).unwrap();
    std::fs::create_dir_all(dir.join("app/src")).unwrap();
    std::fs::write(dir.join("reg/registry.toml"), "format = 1\nkind = \"directory\"\n").unwrap();
    let hash = "0123456789abcdef".repeat(4);
    let lines: String = (0..n).map(|i| format!("release 1.0.{i} {hash} size=10 edition=2027 caps=- uses=- deps=-\n")).collect();
    std::fs::write(dir.join("reg/index/ti/tidy"), format!("format 1\npackage tidy\n{lines}")).unwrap();
    std::fs::write(dir.join("app/siq.toml"), "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2027\"\n").unwrap();
    std::fs::write(dir.join("app/src/main.sq"), "fn main() {\n}\n").unwrap();
    let mut c = Command::new(siq());
    c.current_dir(dir.join("app")).args(["add", "tidy", "--registry", "../reg"]);
    let o = run_cpu_limited(c, 10);
    answers("a long index", &o, 10);
    assert!(o.stderr.contains("the registry has no archive"), "the newest release was chosen: {}", o.stderr);
}

#[test]
fn many_locals_beside_a_task_take_linear_time() {
    // 24 s of processor time in the ownership checks before the fix, half a second after it.
    let body: String = (0..8000).map(|k| format!("let a{k}=t+{k}\nif a{k}%3==0{{\nt+=a{k}\n}}\n")).collect();
    let src = format!("use std.task\nfn main(){{\nlet _u=task.start(||1)\ntask.scope(|s|{{\nlet _h=s.spawn(||2)\nvar t=0\n{body}print(\"{{t}}\")\n}})\n}}\n");
    let o = run("quad-locals-task", &["check", "--brief"], &src, 10);
    answers("many locals beside a task", &o, 10);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
}

#[test]
fn many_operators_beside_many_operator_impls_take_linear_time() {
    // One impl whose result is not of the type of its left operand (`M - Int` is an `Int`) makes the checker look at the impls at each operator.
    let n = 8000;
    let impls: String = (0..n).map(|k| format!("struct A{k}{{\nx:Int\n}}\nimpl Add for A{k}{{\nfn add(self,o:A{k})->A{k}{{\nA{k}{{x:self.x+o.x}}\n}}\n}}\n")).collect();
    let src = format!(
        "struct M{{\nx:Int\n}}\nimpl Sub[Int,Int] for M{{\nfn sub(self,o:Int)->Int{{\nself.x-o\n}}\n}}\n{impls}fn main(){{\nvar t=0\n{}print(\"{{t}}\")\n}}\n",
        "t=t+1\n".repeat(4 * n)
    );
    let o = run("quad-operator-impls", &["check", "--brief"], &src, 10);
    answers("many operators and impls", &o, 10);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
}
