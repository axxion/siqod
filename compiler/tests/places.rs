//! Places (7.29): a value of a list, map, struct or option nested one to four levels deep is changed in place through
//! `push`, `insert`, `set`, `+=` and `=` at its leaf (an integer, a list or a map), by a `mut` parameter, by a `mut`
//! closure parameter, by an `own` parameter, by an `own` closure parameter and in a loop. Every shape of one to three
//! levels is made once (`all_cases`), shapes of four levels are drawn from the seed. The generated program checks that a
//! copy made before the change is not changed and prints every result: the output must be the same on the interpreter
//! (optimized and not), natively (`--check-leaks`) and on wasm when a runtime is installed. An option has no place of its
//! own: its payload is taken out by a `match`, changed and put back. `SIQ_PLACES_SEED=S` and `SIQ_PLACES_PROGRAMS=N` make N
//! more programs of random four-level shapes from seed S (default 0: only the enumerated ones and two drawn).

mod common;

use common::{run_limited, siq_in, trap_message};
use std::path::Path;
use std::process::Command;

struct Rng(u64);
impl Rng {
    fn next(&mut self, n: u64) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 33) % n
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Level {
    List,
    Map,
    Struct,
    Opt,
}

const LEVELS: [Level; 4] = [Level::List, Level::Map, Level::Struct, Level::Opt];

#[derive(Clone, Copy, PartialEq)]
enum Leaf {
    Int,
    List,
    Map,
}

const LEAVES: [Leaf; 3] = [Leaf::Int, Leaf::List, Leaf::Map];

#[derive(Clone)]
struct Case {
    levels: Vec<Level>,
    leaf: Leaf,
}

impl Case {
    fn leaf_ty(&self) -> &'static str {
        match self.leaf {
            Leaf::Int => "Int",
            Leaf::List => "List[Int]",
            Leaf::Map => "Map[Int,Int]",
        }
    }
    /// The type at depth `i` (0 is the whole value) of case `c`.
    fn ty(&self, c: usize, i: usize) -> String {
        if i == self.levels.len() {
            return self.leaf_ty().to_string();
        }
        let inner = self.ty(c, i + 1);
        match self.levels[i] {
            Level::List => format!("List[{inner}]"),
            Level::Map => format!("Map[Int,{inner}]"),
            Level::Struct => format!("S{c}x{i}"),
            Level::Opt => format!("Opt[{inner}]"),
        }
    }
    /// The statements that change the places below `place` (the levels `levels`): each level is written whole through
    /// its own place first (`set`, `insert`, a field), then the next one is entered.
    fn emit(&self, levels: &[Level], place: &str, pick: u64, tag: &mut usize) -> Vec<String> {
        let Some(level) = levels.first() else {
            let p = place;
            return match self.leaf {
                Leaf::Int => vec![format!("{p}={p}*3+2"), format!("{p}+=4")],
                Leaf::List => match pick % 3 {
                    0 => vec![format!("{p}.push(5)"), format!("{p}[0]+=2")],
                    1 => vec![format!("{p}.insert(0,6)"), format!("{p}.push(7)")],
                    _ => vec![format!("{p}.set(0,{p}[0]+1)"), format!("{p}.push({p}.len())")],
                },
                Leaf::Map => match pick % 2 {
                    0 => vec![format!("{p}.insert(3,4)"), format!("{p}.insert(1,{p}[1]+1)")],
                    _ => vec![format!("{p}.insert(1,{p}[1]*2)"), format!("{p}.insert(5,6)")],
                },
            };
        };
        let rest = &levels[1..];
        match level {
            Level::List => {
                let mut v = vec![format!("{place}.set(0,{place}[0])")];
                v.extend(self.emit(rest, &format!("{place}[0]"), pick, tag));
                v
            }
            Level::Map => {
                let mut v = vec![format!("{place}.insert(1,{place}[1])")];
                v.extend(self.emit(rest, &format!("{place}[1]"), pick, tag));
                v
            }
            Level::Struct => {
                let mut v = vec![format!("{place}.f={place}.f")];
                v.extend(self.emit(rest, &format!("{place}.f"), pick, tag));
                v
            }
            Level::Opt => {
                *tag += 1;
                let n = *tag;
                let mut v = vec![format!("match {place}{{"), format!("some(t{n})=>{{"), format!("var u{n}=t{n}")];
                v.extend(self.emit(rest, &format!("u{n}"), pick, tag));
                v.extend([format!("{place}=some(u{n})"), "}".into(), "none=>{}".into(), "}".into()]);
                v
            }
        }
    }
    fn body(&self, x: &str, pick: u64) -> String {
        let mut tag = 0;
        self.emit(&self.levels, x, pick, &mut tag).join("\n")
    }
}

/// Every shape of one to `depth` levels, each with every leaf.
fn all_cases(depth: usize) -> Vec<Case> {
    let mut out = vec![];
    let mut shapes: Vec<Vec<Level>> = vec![vec![]];
    for _ in 0..depth {
        shapes = shapes.iter().flat_map(|s| LEVELS.iter().map(move |l| s.iter().copied().chain([*l]).collect())).collect();
        for s in &shapes {
            for leaf in LEAVES {
                out.push(Case { levels: s.clone(), leaf });
            }
        }
    }
    out
}

fn random_cases(seed: u64, n: usize) -> Vec<Case> {
    let mut rng = Rng(seed.wrapping_mul(0x9E3779B97F4A7C15) ^ 0xD1B54A32D192ED03);
    (0..n)
        .map(|_| Case { levels: (0..4).map(|_| LEVELS[rng.next(4) as usize]).collect(), leaf: LEAVES[rng.next(3) as usize] })
        .collect()
}

fn generate(cases: &[Case]) -> String {
    let mut out = String::new();
    let mut calls = String::new();
    for (c, case) in cases.iter().enumerate() {
        let pick = c as u64 / 3;
        let t = case.ty(c, 0);
        for (i, l) in case.levels.iter().enumerate() {
            if *l == Level::Struct {
                out += &format!("@derive(Eq,Show,Clone)\nstruct S{c}x{i}{{\nf:{}\n}}\n", case.ty(c, i + 1));
            }
        }
        // mk: the value, two elements in each list and map so that a change that reaches the other one shows.
        out += &format!("fn mk{c}()->{t}{{\n");
        match case.leaf {
            Leaf::Int => out += "var v0:Int=1\n",
            Leaf::List => out += "var v0:List[Int]=[1,2]\n",
            Leaf::Map => out += "var v0:Map[Int,Int]=Map.new()\nv0.insert(1,10)\nv0.insert(2,20)\n",
        }
        for i in (0..case.levels.len()).rev() {
            let k = case.levels.len() - i;
            let inner = case.ty(c, i + 1);
            match case.levels[i] {
                Level::List => out += &format!("var v{k}:List[{inner}]=[]\nv{k}.push(v{})\nv{k}.push(v{})\n", k - 1, k - 1),
                Level::Map => out += &format!("var v{k}:Map[Int,{inner}]=Map.new()\nv{k}.insert(1,v{})\nv{k}.insert(2,v{})\n", k - 1, k - 1),
                Level::Struct => out += &format!("let v{k}=S{c}x{i}{{f:v{}}}\n", k - 1),
                Level::Opt => out += &format!("let v{k}:Opt[{inner}]=some(v{})\n", k - 1),
            }
        }
        out += &format!("v{}\n}}\n", case.levels.len());
        out += &format!("fn a{c}(mut x:{t}){{\n{}\n}}\n", case.body("x", pick));
        out += &format!("fn b{c}(own x:{t})->{t}{{\nvar y=x\n{}\ny\n}}\n", case.body("y", pick));
        out += &format!("fn case{c}(){{\nvar x=mk{c}()\nlet orig=x\na{c}(mut x)\nprint(\"{c} a {{x.show()}}\")\nassert orig==mk{c}()\n");
        out += &format!("var z=orig\nlet g=|mut y:{t}|{{\n{}\n}}\ng(mut z)\nprint(\"{c} g {{z.show()}}\")\nassert orig==mk{c}()\n", case.body("y", pick));
        out += &format!("var w=mk{c}()\nfor _i in 0..2{{\n{}\n}}\nprint(\"{c} loop {{w.show()}}\")\n", case.body("w", pick));
        out += &format!("let h=|own y:{t}|{{\nvar q=y\n{}\nq\n}}\nlet r=h(own w)\nprint(\"{c} own {{r.show()}}\")\n}}\n", case.body("q", pick));
        calls += &format!("case{c}()\n");
    }
    out + &format!("fn main(){{\n{calls}}}\n")
}

fn wasm_runtime() -> Option<Vec<String>> {
    if let Ok(cmd) = std::env::var("SIQOD_WASMTIME") {
        return Some(cmd.split_whitespace().map(String::from).collect());
    }
    let works = |cmd: &str| Command::new(cmd).arg("--version").output().is_ok_and(|o| o.status.success());
    if works("wasmtime") {
        return Some(["wasmtime", "-W", "max-wasm-stack=67108864", "--env", "PATH"].map(String::from).to_vec());
    }
    if works("node") {
        let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/wasm_node.mjs");
        return Some(vec!["node".into(), "--no-warnings".into(), script.to_string_lossy().into_owned()]);
    }
    None
}

fn env_num(name: &str, default: u64) -> u64 {
    std::env::var(name).ok().and_then(|v| v.parse().ok()).unwrap_or(default)
}

/// Every backend's output of the program of `cases`, compared with the interpreter's; the problems.
fn check(tag: &str, cases: &[Case]) -> Vec<String> {
    let src = generate(cases);
    let dir = common::scratch(&format!("places{tag}"));
    std::fs::write(dir.join("p.sq"), &src).unwrap();
    let mut problems = vec![];
    let run = |flags: &[&str]| {
        let mut a = vec!["run", "p.sq"];
        a.extend_from_slice(flags);
        siq_in(&dir, &a)
    };
    let reference = run(&[]);
    if reference.status != 0 {
        problems.push(format!("{tag}: the interpreter ends with status {}: {}{}{}", reference.status, reference.stdout.lines().last().unwrap_or(""), trap_message(&reference.stderr), first_lines(&reference.stderr)));
        keep(tag, &src);
        return problems;
    }
    let mut outs: Vec<(String, String)> = vec![];
    let mut compare = |name: &str, out: String| outs.push((name.to_string(), out));
    let o = run(&["--no-opt"]);
    compare("interpreter --no-opt", if o.status == 0 { o.stdout } else { format!("status {}: {}", o.status, trap_message(&o.stderr)) });
    let exe = if cfg!(windows) { "p.exe" } else { "p.out" };
    for (name, flags) in [("native", vec!["--check-leaks"]), ("native --no-opt", vec!["--no-opt", "--check-leaks"])] {
        let mut a = vec!["build", "p.sq", "-o", exe];
        a.extend(flags);
        let b = siq_in(&dir, &a);
        if b.status != 0 {
            problems.push(format!("{tag}: {name} build failed: {}{}", b.stdout, b.stderr));
            continue;
        }
        let mut cmd = Command::new(dir.join(exe));
        cmd.current_dir(&dir);
        let o = run_limited(cmd, 240);
        compare(name, if o.status == 0 { o.stdout } else { format!("status {}: {}", o.status, trap_message(&o.stderr)) });
    }
    if let Some(rt) = wasm_runtime() {
        let b = siq_in(&dir, &["build", "p.sq", "--target", "wasm", "-o", "p.wasm"]);
        if b.status != 0 {
            problems.push(format!("{tag}: wasm build failed: {}{}", b.stdout, b.stderr));
        } else {
            let mut cmd = Command::new(&rt[0]);
            cmd.args(&rt[1..]).arg(dir.join("p.wasm")).current_dir(&dir);
            let o = run_limited(cmd, 240);
            compare("wasm", if o.status == 0 { o.stdout } else { format!("status {}: {}", o.status, trap_message(&o.stderr)) });
        }
    }
    for (name, out) in outs {
        if out != reference.stdout {
            problems.push(format!("{tag}: {name} differs from the interpreter"));
        }
    }
    if !problems.is_empty() {
        keep(tag, &src);
    }
    problems
}

fn first_lines(s: &str) -> String {
    s.lines().take(6).collect::<Vec<_>>().join(" | ")
}

/// The program that shows a problem is kept in `target/places-failures/NAME.sq`.
fn keep(tag: &str, src: &str) {
    let d = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/places-failures");
    let _ = std::fs::create_dir_all(&d);
    let _ = std::fs::write(d.join(format!("{tag}.sq")), src);
}

#[test]
fn places_agree_on_every_backend() {
    let mut jobs: Vec<(String, Vec<Case>)> = all_cases(3).chunks(28).enumerate().map(|(i, c)| (format!("all{i}"), c.to_vec())).collect();
    let first = env_num("SIQ_PLACES_SEED", 0);
    let count = env_num("SIQ_PLACES_PROGRAMS", 2);
    for s in first..first + count {
        jobs.push((format!("seed{s}"), random_cases(s, 28)));
    }
    let problems: Vec<String> = common::parallel(&jobs, |(tag, cases)| check(tag, cases)).into_iter().flatten().collect();
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

fn all_backends(name: &str, src: &str, want: &str) {
    let dir = common::scratch(name);
    std::fs::write(dir.join("p.sq"), src).unwrap();
    let run = siq_in(&dir, &["run", "p.sq"]);
    assert_eq!(run.stdout, want, "{}", run.stderr);
    assert_eq!(siq_in(&dir, &["run", "p.sq", "--no-opt"]).stdout, want);
    let exe = if cfg!(windows) { "p.exe" } else { "p.out" };
    let b = siq_in(&dir, &["build", "p.sq", "-o", exe, "--check-leaks"]);
    assert_eq!(b.status, 0, "{}{}", b.stdout, b.stderr);
    let mut cmd = Command::new(dir.join(exe));
    cmd.current_dir(&dir);
    assert_eq!(run_limited(cmd, 60).stdout, want);
    if let Some(rt) = wasm_runtime() {
        let b = siq_in(&dir, &["build", "p.sq", "--target", "wasm", "-o", "p.wasm"]);
        assert_eq!(b.status, 0, "{}{}", b.stdout, b.stderr);
        let mut cmd = Command::new(&rt[0]);
        cmd.args(&rt[1..]).arg(dir.join("p.wasm")).current_dir(&dir);
        assert_eq!(run_limited(cmd, 60).stdout, want);
    }
}

/// Rows of a list of lists stored over by counted loops (9.735: `opt.version_loop` tests the list and the rows once before the loop, `opt.version_blocks` once before a block
/// that a loop was written out into): what another name holds is copied first (a copy kept before, a row held by a closure, a row in two slots of the list, the same row
/// twice, an `own` parameter whose caller keeps the list, rows pushed to another list between the runs), and a copy made before keeps its numbers. The recorded
/// output is that of the compiler before the change (no loop versioned).
#[test]
fn rows_stored_in_loops_keep_value_semantics() {
    all_backends("places_row_loops", include_str!("places/row_loops.sq"), include_str!("places/row_loops.out"));
}

/// `a | b` patterns (7.29): the name bound in a later alternative is the name of the body, in every alternative, also
/// when the body changes a list declared before the match (the later alternative's binding used to be no local: the
/// value of the first alternative's slot was whatever was there, `push on a non-list`). Struct shorthand, nested
/// alternatives and three of them are covered.
#[test]
fn or_pattern_binds_in_every_alternative() {
    all_backends("places_or", include_str!("places/or_pattern.sq"), "bc wp\n7 8 5\n1 10 4 40 5\nz,-,y,m\n3,4,5 5,6,7\n");
}

/// The alternatives of an `|` pattern bind the name with one type: `A(n) | B(n)` with a `Str` and an `Int` is refused (it ran
/// `length of Int(5)` as a trap before).
#[test]
fn or_pattern_alternatives_must_bind_one_type() {
    let src = "enum E{\nA(Str)\nB(Int)\n}\nfn f(e:E)->Int{\nmatch e{\nE.B(n)|E.A(n)=>n.len()\n}\n}\nfn main(){\nprint(\"{f(E.B(5))}\")\n}\n";
    assert!(common::codes(src).contains(&"E0400".to_string()), "{:?}", common::codes(src));
}
