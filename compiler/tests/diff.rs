//! Differential testing of the backends (6.3b): random well-typed programs (`progen`, deterministic from a seed) must
//! print the same and end the same on the SIR interpreter, natively (optimized and not), on wasm when a runtime is
//! installed and, on Linux hosts with `qemu-aarch64`, as AArch64 code. Any difference is a compiler bug; the program
//! that shows it is kept in `compiler/target/diff-failures/seed-N.sq` and `SIQ_DIFF_SEED=N SIQ_DIFF_PROGRAMS=1`
//! repeats it.
//!
//! `SIQ_DIFF_PROGRAMS=N` (default 12) is how many programs a run makes, `SIQ_DIFF_SEED=S` (default 1) the seed of the
//! first; a long run is `SIQ_DIFF_PROGRAMS=2000 cargo test --release --test diff`.

mod common;
mod progen;

use common::{Out, parallel, run_exe, run_limited, siq_in, text, trap_message};
use progen::{Expect, FEATURES, NOT_GENERATED, generate};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;

fn env_num(name: &str, default: u64) -> u64 {
    std::env::var(name).ok().and_then(|v| v.parse().ok()).unwrap_or(default)
}

/// The command that runs a wasm module (the module's path follows it), if there is one.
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

/// The qemu that runs programs of `arch` (`aarch64`, `riscv64`) on a Linux host, the static build first.
fn qemu_for(arch: &str) -> Option<String> {
    if !cfg!(target_os = "linux") {
        return None;
    }
    [format!("qemu-{arch}-static"), format!("qemu-{arch}")].into_iter().find(|q| Command::new(q).arg("--version").output().is_ok_and(|o| o.status.success()))
}

fn qemu_aarch64() -> bool {
    cfg!(target_os = "linux") && Command::new("qemu-aarch64").arg("--version").output().is_ok_and(|o| o.status.success())
}

/// What a run came to: the output (standard output only), the status, and the message of a trap (read from standard
/// error, so a trap that went to the wrong stream is an empty message here and a difference).
#[derive(PartialEq, Debug, Clone)]
struct Outcome {
    stdout: String,
    status: i32,
    trap: String,
}

/// Does a backend's outcome agree with the interpreter's? Output, status and the words of a trap, the values in
/// them included (`index 5 out of bounds for length 3`, 6.3b2), on every backend.
fn agree(_name: &str, got: &Outcome, reference: &Outcome) -> bool {
    got == reference
}

fn outcome(o: &Out) -> Outcome {
    Outcome { stdout: o.stdout.clone(), status: o.status, trap: if o.status == 0 { String::new() } else { trap_message(&o.stderr) } }
}

/// Every backend's outcome for the program in `dir/p.sq`: `(name, outcome or the build's failure)`.
fn run_all(dir: &Path, wasm: &Option<Vec<String>>, arm: bool) -> Vec<(&'static str, Result<Outcome, String>)> {
    let mut results = vec![];
    let siq_run = |flags: &[&str]| {
        let mut args = vec!["run", "p.sq"];
        args.extend_from_slice(flags);
        siq_in(dir, &args)
    };
    let o = siq_run(&[]);
    results.push(("interpreter", if o.status == 1 || o.status == 2 { Err(format!("{}{}", o.stdout, o.stderr)) } else { Ok(outcome(&o)) }));
    if results[0].1.is_err() {
        return results;
    }
    let o = siq_run(&["--no-opt"]);
    results.push(("interpreter --no-opt", Ok(outcome(&o))));
    let native = |name: &'static str, flags: &[&str], out: &str| {
        let mut args = vec!["build", "p.sq", "-o", out];
        args.extend_from_slice(flags);
        let b = siq_in(dir, &args);
        if b.status != 0 {
            return (name, Err(format!("build failed:\n{}{}", b.stdout, b.stderr)));
        }
        let exe = dir.join(out);
        let mut cmd = Command::new(&exe);
        cmd.current_dir(dir);
        (name, Ok(outcome(&run_limited(cmd, 120))))
    };
    results.push(native("native", &[], if cfg!(windows) { "p.exe" } else { "p.out" }));
    results.push(native("native --no-opt", &["--no-opt"], if cfg!(windows) { "q.exe" } else { "q.out" }));
    if let Some(rt) = wasm {
        let b = siq_in(dir, &["build", "p.sq", "--target", "wasm", "-o", "p.wasm"]);
        if b.status != 0 {
            // What the module cannot hold (`E0218`: SIMD in `Str.split`, sockets, files) is refused, not wrong.
            if !b.stderr.contains("E0218") {
                results.push(("wasm", Err(format!("build failed:\n{}{}", b.stdout, b.stderr))));
            }
        } else {
            let mut cmd = Command::new(&rt[0]);
            cmd.args(&rt[1..]).arg(dir.join("p.wasm")).current_dir(dir);
            results.push(("wasm", Ok(outcome(&run_limited(cmd, 120)))));
        }
    }
    if arm {
        let b = siq_in(dir, &["build", "p.sq", "--target", "linux-arm64", "-o", "p.arm"]);
        if b.status != 0 {
            results.push(("linux-arm64", Err(format!("build failed:\n{}{}", b.stdout, b.stderr))));
        } else {
            let mut cmd = Command::new(qemu_for("aarch64").unwrap_or_else(|| "qemu-aarch64".into()));
            cmd.arg(dir.join("p.arm")).current_dir(dir);
            results.push(("linux-arm64 (qemu)", Ok(outcome(&run_limited(cmd, 240)))));
        }
    }
    let _ = run_exe;
    results
}

fn failures_dir() -> PathBuf {
    let d = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/diff-failures");
    let _ = std::fs::create_dir_all(&d);
    d
}

/// The programs of seeds `first..first+count` on every backend; the findings, one text per failing seed.
fn check_seeds(first: u64, count: u64) -> Vec<String> {
    check_list(&(first..first + count).collect::<Vec<u64>>())
}

/// The programs of these seeds on every backend.
fn check_list(seeds: &[u64]) -> Vec<String> {
    let wasm = wasm_runtime();
    let arm = qemu_aarch64();
    let results = parallel(seeds, |&seed| {
        if std::env::var_os("SIQ_DIFF_TRACE").is_some() {
            eprintln!("generating seed {seed}");
        }
        let prog = match std::panic::catch_unwind(|| generate(seed)) {
            Ok(p) => p,
            Err(_) => {
                let prog = progen::Program { source: String::new(), expect: Expect::Finishes, features: Default::default() };
                return (seed, prog, vec![format!("the generator panicked for seed {seed}")]);
            }
        };
        let dir = common::scratch(&format!("diff{seed}"));
        std::fs::write(dir.join("p.sq"), &prog.source).unwrap();
        let all = run_all(&dir, &wasm, arm);
        let _ = std::fs::remove_dir_all(&dir);
        let mut problems = vec![];
        let reference = match &all[0].1 {
            Ok(o) => o.clone(),
            Err(e) => {
                problems.push(format!("the generated program does not compile (a bug of the generator or of the checker):\n{e}"));
                return (seed, prog, problems);
            }
        };
        match &prog.expect {
            Expect::Finishes if reference.status != 0 => problems.push(format!("the program was to finish but ended with status {} ({})", reference.status, reference.trap)),
            Expect::Traps(_) if reference.status != 101 => problems.push(format!("the program was to trap but ended with status {}", reference.status)),
            _ => {}
        }
        for (name, r) in &all[1..] {
            match r {
                Err(e) => problems.push(format!("{name}: {e}")),
                Ok(o) if !agree(name, o, &reference) => {
                    let first_diff = o.stdout.lines().zip(reference.stdout.lines()).position(|(a, b)| a != b);
                    let at = first_diff.map_or_else(|| format!("(output lengths {} and {} lines)", o.stdout.lines().count(), reference.stdout.lines().count()), |i| format!("first differing line {}: {:?} against the interpreter's {:?}", i + 1, o.stdout.lines().nth(i).unwrap_or(""), reference.stdout.lines().nth(i).unwrap_or("")));
                    problems.push(format!("{name} differs from the interpreter: status {} against {}, trap {:?} against {:?}, {at}", o.status, reference.status, o.trap, reference.trap));
                }
                Ok(_) => {}
            }
        }
        (seed, prog, problems)
    });
    let mut findings = vec![];
    for (seed, prog, problems) in results {
        if !problems.is_empty() {
            let path = failures_dir().join(format!("seed-{seed}.sq"));
            let _ = std::fs::write(&path, &prog.source);
            findings.push(format!("seed {seed} ({}):\n  {}", path.display(), problems.join("\n  ")));
        }
    }
    findings
}

#[test]
fn random_programs_agree_on_every_backend() {
    let count = env_num("SIQ_DIFF_PROGRAMS", 12);
    let first = env_num("SIQ_DIFF_SEED", 1);
    let findings = check_seeds(first, count);
    assert!(findings.is_empty(), "{} of {count} programs differ between backends:\n{}", findings.len(), findings.join("\n"));
}

/// The seeds the coverage tests look at (the programs of seeds `1..=COVERAGE_SEEDS`), and how many programs must make a
/// construct for it to count as covered (a probability that drops, by a change of a table of the generator, shows here).
const COVERAGE_SEEDS: u64 = 120;
const MIN_PROGRAMS: usize = 3;

/// For each construct of `FEATURES`, the seeds of `1..=COVERAGE_SEEDS` whose program makes it, and a few seeds that
/// together make all of them (greedily: the program with the most constructs not yet covered first).
fn coverage() -> &'static (BTreeMap<&'static str, Vec<u64>>, Vec<u64>) {
    static C: std::sync::OnceLock<(BTreeMap<&'static str, Vec<u64>>, Vec<u64>)> = std::sync::OnceLock::new();
    C.get_or_init(|| {
        let seeds: Vec<u64> = (1..=COVERAGE_SEEDS).collect();
        let programs: Vec<(u64, BTreeSet<&'static str>)> = parallel(&seeds, |&seed| (seed, generate(seed).features));
        let mut by_feature: BTreeMap<&'static str, Vec<u64>> = BTreeMap::new();
        for (seed, feats) in &programs {
            for f in feats {
                by_feature.entry(*f).or_default().push(*seed);
            }
        }
        let mut left: BTreeSet<&'static str> = by_feature.keys().copied().collect();
        let mut cover = vec![];
        while !left.is_empty() {
            let best = programs.iter().max_by_key(|(seed, feats)| (feats.iter().filter(|f| left.contains(*f)).count(), std::cmp::Reverse(*seed))).unwrap();
            cover.push(best.0);
            for f in &best.1 {
                left.remove(f);
            }
        }
        (by_feature, cover)
    })
}

/// The generator makes every construct of `FEATURES` (6.3b4), in at least `MIN_PROGRAMS` of the first
/// `COVERAGE_SEEDS` programs, and nothing that is not in the list: a construct added to the generator without its
/// name, or one whose probability fell to nothing, fails here. What it does not make is `NOT_GENERATED`, with the reason.
#[test]
fn the_generator_makes_every_construct_of_the_language_it_lists() {
    let (by_feature, _) = coverage();
    let unknown: Vec<&&str> = by_feature.keys().filter(|f| !FEATURES.contains(f)).collect();
    assert!(unknown.is_empty(), "the generator makes constructs that FEATURES does not list: {unknown:?}");
    let rare: Vec<String> = FEATURES.iter().filter(|f| by_feature.get(*f).map_or(0, |v| v.len()) < MIN_PROGRAMS).map(|f| format!("{f} ({} programs)", by_feature.get(f).map_or(0, |v| v.len()))).collect();
    assert!(rare.is_empty(), "constructs the generator makes in fewer than {MIN_PROGRAMS} of {COVERAGE_SEEDS} programs: {rare:?}");
    let unique: BTreeSet<&&str> = FEATURES.iter().collect();
    assert_eq!(unique.len(), FEATURES.len(), "a name twice in FEATURES");
    assert!(NOT_GENERATED.iter().all(|(f, why)| !FEATURES.contains(f) && !why.is_empty()));
}

/// A few programs that make every construct together run on every backend (the interpreter, native code with and
/// without the optimizer, wasm and AArch64 where they run): the constructs of 6.3b4 are compared in the normal run, not
/// only in a long one.
#[test]
fn programs_with_every_construct_agree_on_every_backend() {
    let (_, cover) = coverage();
    assert!(cover.len() <= 40, "{} programs to cover the constructs", cover.len());
    let findings = check_list(cover);
    assert!(findings.is_empty(), "{} of {} programs differ between backends:\n{}", findings.len(), cover.len(), findings.join("\n"));
}

/// The words every backend says for each kind of trap (6.3b2): the interpreter, native code (with and without the
/// optimizer), wasm and AArch64 where they run. A new kind in `progen` needs its words here.
const TRAP_WORDS: [(&str, &str); 41] = [
    ("oob", "index 7 out of bounds for length 3"),
    ("divz", "division by zero"),
    ("unwrap", "called `unwrap` on `none`"),
    ("overflow", "integer overflow: does not fit in Int"),
    ("narrow", "300 does not fit in U8"),
    ("slice", "slice 0..9 out of bounds for length 3"),
    ("assert", "assertion failed: a == 2"),
    ("pow", "requires #1 of `pow` failed"),
    ("oob-neg", "index -4 out of bounds for length 3"),
    ("set", "index 5 out of bounds for length 3"),
    ("insert", "index 6 out of bounds for length 3"),
    ("remove", "index 3 out of bounds for length 3"),
    ("list-slice", "slice 1..8 out of bounds for length 3"),
    ("list-slice-back", "slice 2..1 out of bounds for length 3"),
    ("str-slice-wide", "slice 1..9 out of bounds for length 3"),
    ("bytes-slice", "slice 0..9 out of bounds for length 3"),
    ("byte-at", "index 5 out of bounds for length 3"),
    ("buf-get", "index 4 out of bounds for length 4"),
    ("buf-set", "index -1 out of bounds for length 4"),
    ("buf-copy", "slice 2..5 out of bounds for length 4"),
    ("shl", "shift by 70 is out of range for a 64-bit integer"),
    ("shr-neg", "shift by -1 is out of range for a 64-bit integer"),
    ("shl-i32", "shift by 40 is out of range for a 32-bit integer"),
    ("overflow-i32", "integer overflow: does not fit in I32"),
    ("overflow-mul", "integer overflow: does not fit in Int"),
    ("overflow-u8", "integer overflow: does not fit in U8"),
    ("overflow-neg", "integer overflow: does not fit in Int"),
    ("overflow-u64", "integer overflow: does not fit in U64"),
    ("convert-i32", "3000000000 does not fit in I32"),
    ("convert-neg", "-1 does not fit in U64"),
    ("convert-u64", "12000000000000000000 does not fit in Int"),
    ("convert-float", "a float does not fit in Int"),
    ("unwrap-err", "called `unwrap` on an error: bad"),
    ("assert-msg", "assertion failed: not two"),
    ("panic", "went wrong at 3"),
    ("array-oob", "index 7 out of bounds for length 3"),
    ("array-oob-neg", "index -4 out of bounds for length 3"),
    ("array-set", "index 5 out of bounds for length 3"),
    ("str-index", "index 9 out of bounds for length 3"),
    ("str-index-neg", "index -1 out of bounds for length 3"),
    ("assert-interp", "assertion failed: not two but 1"),
];

#[test]
fn every_kind_of_trap_says_the_same_words_on_every_backend() {
    let programs = progen::trap_programs();
    assert_eq!(programs.len(), TRAP_WORDS.len(), "a kind of trap without its words (or the other way round)");
    let wasm = wasm_runtime();
    let arm = qemu_aarch64();
    let kinds: Vec<(&str, String)> = programs;
    let findings: Vec<String> = parallel(&kinds, |(kind, source)| {
        let want = TRAP_WORDS.iter().find(|(k, _)| k == kind).map(|(_, w)| *w).unwrap_or_else(|| panic!("no words for {kind}"));
        let dir = common::scratch(&format!("trapkind-{kind}"));
        std::fs::write(dir.join("p.sq"), source).unwrap();
        let all = run_all(&dir, &wasm, arm);
        let _ = std::fs::remove_dir_all(&dir);
        let mut problems = vec![];
        for (name, r) in &all {
            match r {
                Err(e) => problems.push(format!("{kind}: {name}: {e}")),
                Ok(o) => {
                    let got = Outcome { stdout: o.stdout.replace("\r\n", "\n"), ..o.clone() };
                    if (got.status, got.stdout.as_str(), got.trap.as_str()) != (101, "before the trap\n", want) {
                        problems.push(format!("{kind}: {name}: status {}, output {:?}, trap {:?}; wanted 101, the line before the trap and {want:?}", got.status, got.stdout, got.trap));
                    }
                }
            }
        }
        problems
    })
    .into_iter()
    .flatten()
    .collect();
    assert!(findings.is_empty(), "{}", findings.join("\n"));
}

/// An index or a bound of a slice of type `U64` past every length traps with the value as the `U64` it is, not as the `Int` its bits are, in the same
/// words on every backend; a `U64` index inside the bounds reads and writes as any other.
#[test]
fn an_index_of_type_u64_says_its_value_on_every_backend() {
    let cases: &[(&str, &str, &str)] = &[
        ("list-get", "let xs=[10,20]\nprint(xs[i])", "index 9223372036854775808 out of bounds for length 2"),
        ("list-set", "var xs=[10,20]\nxs[i]=1\nprint(xs)", "index 9223372036854775808 out of bounds for length 2"),
        ("list-add", "var xs=[10,20]\nxs[i]+=1\nprint(xs)", "index 9223372036854775808 out of bounds for length 2"),
        ("nested", "var g=[[1],[2]]\ng[0][i]=1\nprint(g)", "index 9223372036854775808 out of bounds for length 1"),
        ("array-get", "let a:Array[Int,3]=[1,2,3]\nprint(a[i])", "index 9223372036854775808 out of bounds for length 3"),
        ("array-set", "var a:Array[Int,3]=[1,2,3]\na[i]=4\nprint(a[0])", "index 9223372036854775808 out of bounds for length 3"),
        ("text", "let s=\"h\\u{e9}y\"\nprint(s[i])", "index 9223372036854775808 out of bounds for length 3"),
        ("bytes", "let b=\"ab\".to_bytes()\nprint(b[i])", "index 9223372036854775808 out of bounds for length 2"),
        ("buf", "let b:Buf[U8]=Buf.new(2)\nprint(b[i])", "index 9223372036854775808 out of bounds for length 2"),
        ("slice", "let xs=[10,20]\nprint(xs[0..i])", "slice 0..9223372036854775808 out of bounds for length 2"),
        ("slice-from", "let xs=[10,20]\nprint(xs[i..])", "slice 9223372036854775808..2 out of bounds for length 2"),
        ("slice-to", "let xs=[10,20]\nprint(xs[..=i])", "slice 0..9223372036854775808 out of bounds for length 2"),
        ("text-slice", "let s=\"ab\"\nprint(s[i..i])", "slice 9223372036854775808..9223372036854775808 out of bounds for length 2"),
        ("inside", "var xs=[10,20,30]\nlet j=i>>63\nxs[j]+=1\nprint(\"{xs[j]} {xs[j..]} {xs[..=j]} {\"abc\"[j]} {\"abc\"[j..]}\")", ""),
    ];
    let wasm = wasm_runtime();
    let arm = qemu_aarch64();
    for (kind, body, words) in cases {
        let dir = common::scratch(&format!("u64index-{kind}"));
        std::fs::write(dir.join("p.sq"), format!("fn top()->U64{{\n9223372036854775808\n}}\nfn main(){{\nlet i=top()\nprint(\"before\")\n{body}\n}}\n")).unwrap();
        for (name, r) in run_all(&dir, &wasm, arm) {
            let o = r.unwrap_or_else(|e| panic!("{kind}: {name}: {e}"));
            let out = o.stdout.replace("\r\n", "\n");
            let want = if words.is_empty() { (0, "before\n21 [21, 30] [10, 21] b bc\n") } else { (101, "before\n") };
            assert_eq!((o.status, out.as_str(), o.trap.as_str()), (want.0, want.1, *words), "{kind}: {name}");
        }
    }
}

/// `s[i]` of a text is the character `i` (code points, as `s[a..b]` counts them) on every backend (6.3b2a: natively it
/// was `E0481`), and a message with an interpolation of `assert` is printed like a literal one.
#[test]
fn a_text_index_is_a_character_on_every_backend() {
    let src = "fn main(){\nlet s=\"h\\u{e9}llo w\\u{f6}rld\"\nvar i=0\nwhile i<s.chars().len(){\nprint(\"{i} {s[i]} {s[i].code()}\")\ni+=3\n}\nlet t=\"\\u{1F600}x\"\nprint(\"{t[0]}{t[1]}\")\nprint(s[s.chars().len()-1])\n}\n";
    let want = "0 h 104\n3 l 108\n6 w 119\n9 l 108\n\u{1F600}x\nd\n";
    let dir = common::scratch("text-index");
    std::fs::write(dir.join("p.sq"), src).unwrap();
    let wasm = wasm_runtime();
    let all = run_all(&dir, &wasm, qemu_aarch64());
    let _ = std::fs::remove_dir_all(&dir);
    assert!(all.len() >= 4, "{all:?}");
    for (name, r) in &all {
        match r {
            Ok(o) => assert_eq!((o.status, o.stdout.replace("\r\n", "\n").as_str()), (0, want), "{name}"),
            Err(e) => panic!("{name}: {e}"),
        }
    }
}

/// The outcome of `src` on every backend that runs here, the interpreter's first; every other one must be the same
/// (output, status and the words of a trap).
fn everywhere(tag: &str, src: &str, wasm: &Option<Vec<String>>, arm: bool) -> Outcome {
    let dir = common::scratch(tag);
    std::fs::write(dir.join("p.sq"), src).unwrap();
    let mut all = run_all(&dir, wasm, arm);
    // RISC-V under qemu too, where there is one: its code is the x86-64 instructions translated, so the edges of the
    // arithmetic are worth a run of their own.
    if let Some(q) = qemu_for("riscv64").filter(|_| arm) {
        let b = siq_in(&dir, &["build", "p.sq", "--target", "linux-riscv64", "-o", "p.rv"]);
        if b.status != 0 {
            all.push(("linux-riscv64", Err(format!("build failed:
{}{}", b.stdout, b.stderr))));
        } else {
            let mut cmd = Command::new(q);
            cmd.arg(dir.join("p.rv")).current_dir(&dir);
            all.push(("linux-riscv64 (qemu)", Ok(outcome(&run_limited(cmd, 240)))));
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
    assert!(all.len() >= 4, "{tag}: {all:?}");
    let reference = match &all[0].1 {
        Ok(o) => Outcome { stdout: o.stdout.replace("\r\n", "\n"), ..o.clone() },
        Err(e) => panic!("{tag}: the interpreter: {e}"),
    };
    for (name, r) in &all[1..] {
        match r {
            Err(e) => panic!("{tag}: {name}: {e}"),
            Ok(o) => assert_eq!(Outcome { stdout: o.stdout.replace("\r\n", "\n"), ..o.clone() }, reference, "{tag}: {name} differs from the interpreter"),
        }
    }
    reference
}

/// `Int.min % -1` is 0 on every backend (the remainder is not the quotient's overflow), where `Int.min / -1` traps
/// (7.22, red-team F1: the interpreter said 0 and native code and wasm trapped). Constants (folded) and values
/// made at run time (a loop the optimizer leaves alone), 64-bit and narrow types.
#[test]
fn the_least_int_remainder_minus_one_is_zero_on_every_backend() {
    let wasm = wasm_runtime();
    let arm = qemu_for("aarch64").is_some();
    let dbl = "fn dbl(n:Int)->Int{\nvar m=-1\nvar i=0\nwhile i<n{\nm=m*2\ni+=1\n}\nm\n}\n";
    let src = format!(
        "{dbl}fn main(){{\nlet c=-9223372036854775807-1\nlet m=dbl(63)\nlet d=dbl(0)\nprint(c%-1)\nprint(m%-1)\nprint(m%d)\nprint((m+1)%d)\nprint(c%1)\nprint(m%2)\nprint(7%d)\nprint((0-7)%-1)\nlet k:I32=-2147483647-1\nprint(k%-1)\nlet e:I32=d.to[I32]()\nprint(k%e)\nlet u:U64=9223372036854775808\nprint(u%3)\nprint(c%dbl(1))\n}}\n"
    );
    let o = everywhere("min-rem", &src, &wasm, arm);
    assert_eq!((o.status, o.stdout.as_str()), (0, "0\n0\n0\n0\n0\n0\n0\n0\n0\n0\n2\n0\n"));
    for (tag, body) in [
        ("min-div-const", "let c=-9223372036854775807-1\nprint(c/-1)"),
        ("min-div-run", "let m=dbl(63)\nprint(m/dbl(0))"),
        ("min-div-run-const", "let m=dbl(63)\nprint(m/-1)"),
    ] {
        let src = format!("{dbl}fn main(){{\nprint(\"before\")\n{body}\n}}\n");
        let o = everywhere(tag, &src, &wasm, arm);
        assert_eq!((o.status, o.stdout.as_str(), o.trap.as_str()), (101, "before\n", "integer overflow: does not fit in Int"), "{tag}");
    }
}

/// A float converts to an integer type when its truncation fits, on every backend (7.22, red-team F2: 2^63 was
/// `9223372036854775808` on the interpreter and a trap natively and on wasm): at, just inside and just outside the
/// bounds of the 64-bit, 32-bit and 8-bit types, for `Float` and `F32`, written as constants and made at run time.
#[test]
fn a_float_at_the_bound_of_an_integer_type_converts_or_traps_alike_on_every_backend() {
    let wasm = wasm_runtime();
    let arm = qemu_for("aarch64").is_some();
    let prelude = "fn p2(n:Int)->Float{\nvar x=1.0\nvar i=0\nwhile i<n{\nx=x*2.0\ni+=1\n}\nx\n}\n";
    // (expression, what it prints or the trap)
    let cases: [(&str, Result<&str, &str>); 26] = [
        ("(9223372036854775808.0).to[Int]()", Err("a float does not fit in Int")),
        ("(9223372036854775807.0).to[Int]()", Err("a float does not fit in Int")),
        ("p2(63).to[Int]()", Err("a float does not fit in Int")),
        ("(9223372036854775808.0).to[F32]().to[Int]()", Err("a float does not fit in Int")),
        ("p2(63).to[F32]().to[Int]()", Err("a float does not fit in Int")),
        ("(-9223372036854775808.0).to[Int]()", Ok("-9223372036854775808")),
        ("(-p2(63)).to[Int]()", Ok("-9223372036854775808")),
        ("(-9223372036854777856.0).to[Int]()", Err("a float does not fit in Int")),
        ("(9223372036854774784.0).to[Int]()", Ok("9223372036854774784")),
        ("(p2(63)-1024.0).to[Int]()", Ok("9223372036854774784")),
        ("(9223371487098961920.0).to[F32]().to[Int]()", Ok("9223371487098961920")),
        ("(9223372036854775808.0).to[U64]()", Ok("9223372036854775808")),
        ("(p2(64)-2048.0).to[U64]()", Ok("18446744073709549568")),
        ("(18446744073709551616.0).to[U64]()", Err("a float does not fit in U64")),
        ("p2(64).to[U64]()", Err("a float does not fit in U64")),
        ("(-1.0).to[U64]()", Err("a float does not fit in U64")),
        ("(2147483647.0).to[I32]()", Ok("2147483647")),
        ("(2147483648.0).to[I32]()", Err("a float does not fit in I32")),
        ("(-2147483648.0).to[I32]()", Ok("-2147483648")),
        ("(-2147483649.0).to[I32]()", Err("a float does not fit in I32")),
        ("p2(31).to[I32]()", Err("a float does not fit in I32")),
        ("(4294967295.0).to[U32]()", Ok("4294967295")),
        ("(4294967296.0).to[U32]()", Err("a float does not fit in U32")),
        ("(255.75).to[U8]()", Ok("255")),
        ("(256.0).to[U8]()", Err("a float does not fit in U8")),
        ("(-0.5).to[U8]()", Ok("0")),
    ];
    for (i, (expr, want)) in cases.iter().enumerate() {
        let src = format!("{prelude}fn main(){{\nprint(\"before\")\nprint({expr})\n}}\n");
        let o = everywhere(&format!("float-bound-{i}"), &src, &wasm, arm);
        match want {
            Ok(v) => assert_eq!((o.status, o.stdout.as_str()), (0, format!("before\n{v}\n").as_str()), "{expr}"),
            Err(t) => assert_eq!((o.status, o.stdout.as_str(), o.trap.as_str()), (101, "before\n", *t), "{expr}"),
        }
    }
}

/// A recursion 10,000 deep runs on the interpreter, natively and on wasm, whether the call stands last or not (a tail call is a call, O1), and a runaway one
/// ends in the same trap on all of them (7.22, red-team F4: the interpreter's budget was 10,000 calls, so a program
/// 10,000 deep trapped there and ran elsewhere). The interpreter counts calls (12,000), the others run out of stack. 11,900 is near the
/// interpreter's limit on purpose: the native frame of `Interp.run` has to stay small enough for 12,000 calls on the 8 MiB stack (9.576).
#[test]
fn a_recursion_ten_thousand_deep_runs_on_every_backend_and_a_runaway_one_traps_alike() {
    let wasm = wasm_runtime();
    let arm = qemu_for("aarch64").is_some();
    let deep = "fn f(n:Int)->Int{\nif n==0{\n0\n}else{\n1+f(n-1)\n}\n}\nfn main(){\nprint(f(10000))\nprint(f(11000))\nprint(f(11900))\n}\n";
    let o = everywhere("deep-10000", deep, &wasm, arm);
    assert_eq!((o.status, o.stdout.as_str()), (0, "10000\n11000\n11900\n"));
    let tail = "fn f(n:Int,a:Int)->Int{\nif n==0{\na\n}else{\nf(n-1,a+1)\n}\n}\nfn main(){\nprint(f(10000,0))\nprint(f(11900,0))\n}\n";
    let o = everywhere("deep-tail", tail, &wasm, arm);
    assert_eq!((o.status, o.stdout.as_str()), (0, "10000\n11900\n"));
    // Node ends a wasm module itself with these words (`wasmtime` has its own words and status), so only that host
    // takes part.
    let node = wasm.filter(|rt| rt[0] == "node");
    let runaway = "fn f(n:Int)->Int{\nif n==0{\nreturn 0\n}\n1+f(n+1)\n}\nfn main(){\nprint(\"before\")\nprint(f(1))\n}\n";
    let o = everywhere("runaway", runaway, &node, false);
    assert_eq!((o.status, o.stdout.as_str(), o.trap.as_str()), (101, "before\n", "stack overflow: recursion too deep"));
    let runaway = "fn f(n:Int,a:Int)->Int{\nif n==0{\nreturn a\n}\nf(n+1,a)\n}\nfn main(){\nprint(\"before\")\nprint(f(1,0))\n}\n";
    let o = everywhere("runaway-tail", runaway, &node, false);
    assert_eq!((o.status, o.stdout.as_str(), o.trap.as_str()), (101, "before\n", "stack overflow: recursion too deep"));
}

/// A runaway recursion on wasm ends as native code ends it (6.3b2a): the words of the runtime's trap and status 101,
/// by the host of the module (a stack overflow is the engine's: the module counts nothing per call). `wasmtime` ends
/// the module itself, with its own message and status 134, so this runs on the `node` host of the tests only.
#[test]
fn a_runaway_recursion_on_wasm_ends_with_the_words_of_the_runtime() {
    // The host needs a `node` whose `wasi` has `getImportObject` (20 and later; older ones cannot run it at all).
    let probe = "process.exit(typeof require('node:wasi').WASI.prototype.getImportObject === 'function' ? 0 : 1)";
    if !Command::new("node").args(["--no-warnings", "-e", probe]).output().is_ok_and(|o| o.status.success()) {
        eprintln!("skipped: no `node` with `wasi.getImportObject`");
        return;
    }
    let src = "fn f(n:Int)->Int{\nif n==0{\nreturn 0\n}\n1+f(n+1)\n}\nfn main(){\nprint(\"before\")\nprint(f(1))\n}\n";
    let dir = common::scratch("wasm-overflow");
    std::fs::write(dir.join("p.sq"), src).unwrap();
    let b = siq_in(&dir, &["build", "p.sq", "--target", "wasm", "-o", "p.wasm"]);
    assert_eq!(b.status, 0, "{}{}", b.stdout, b.stderr);
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/wasm_node.mjs");
    let mut cmd = Command::new("node");
    cmd.arg("--no-warnings").arg(&script).arg(dir.join("p.wasm")).current_dir(&dir);
    let o = outcome(&run_limited(cmd, 120));
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!((o.status, o.stdout.replace("\r\n", "\n").as_str(), o.trap.as_str()), (101, "before\n", "stack overflow: recursion too deep"));
}

#[test]
fn the_generator_is_deterministic_and_varied() {
    let a = generate(7);
    let b = generate(7);
    assert_eq!(a.source, b.source);
    let distinct: std::collections::BTreeSet<String> = (1..30).map(|s| generate(s).source).collect();
    assert_eq!(distinct.len(), 29);
    assert!(
        (1..200).any(|s| matches!(generate(s).expect, Expect::Traps(_))),
        "no generated program traps"
    );
}

/// What `src` prints on the interpreter and natively.
fn both(name: &str, src: &str) -> (String, String) {
    let i = common::interp(src).unwrap_or_else(|e| panic!("{name}: the interpreter trapped: {e}"));
    let exe = common::build_exe(name, src, &[]).unwrap_or_else(|e| panic!("{name}: {e}"));
    let n = text(&run_exe(&exe, &[]).stdout);
    let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    (i, n)
}

/// Compiler bugs the generated programs showed, each as the smallest program that did.
#[test]
fn bugs_the_generator_found_stay_fixed() {
    // A trait of the program implemented for built-in types satisfied no generic bound.
    let src = "trait Scale{\nfn scale(self,k:Int)->Self\n}\nimpl Scale for Int{\nfn scale(self,k:Int)->Int{\nself*k\n}\n}\nimpl Scale for Str{\nfn scale(self,k:Int)->Str{\nself.repeat(k)\n}\n}\nfn twice[T:Scale](x:T,k:Int)->T{\nx.scale(k).scale(2)\n}\nfn main(){\nprint(twice(5,3))\nprint(twice(\"ab\",1))\n}\n";
    assert_eq!(both("scale", src), ("30\nabab\n".to_string(), "30\nabab\n".to_string()));
    // Explicit conversions in a chain: `n.to[I16]().to[Int]()` lost the argument of the outer call.
    let src = "fn main(){\nlet n=300\nprint(n.to[I16]().to[Int]())\nprint((n%256).to[U8]().to[Int]().to[Float]())\n}\n";
    assert_eq!(both("chain", src), ("300\n44.0\n".to_string(), "300\n44.0\n".to_string()));
    // A borrowed list returned after a wait: the interpreter let go of it at the `drop` that follows the `dup` the
    // state machine keeps, and gave back `()`.
    let src = "use std.task\nfn par_sum(xs:List[Int])->Int !async{\ntask.scope(|s|{\nlet hs=xs.chunks(2).map(|c|s.spawn(||c.sum()))\nhs.map(|h|h.join()).sum()\n})\n}\nfn keep(p:List[Int])->List[Int]{\nlet v=par_sum([1])\np\n}\nfn main(){\nprint(keep([1,2]))\n}\n";
    assert_eq!(both("after_wait", src), ("[1, 2]\n".to_string(), "[1, 2]\n".to_string()));
    // `>>` of a `U64` above the largest `Int` trapped in the interpreter (`(1<<63)-1` overflowed in its own mask).
    let src = "fn main(){\nlet x:U64=18446744073709551615\nprint(x>>1)\nprint(x>>63)\nprint((x-5)>>4)\n}\n";
    let want = "9223372036854775807\n1\n1152921504606846975\n".to_string();
    assert_eq!(both("u64_shr", src), (want.clone(), want));
}

/// A call takes a place it changes (the receiver of a `mut self` method, a `mut` argument) after its other arguments are
/// evaluated, so `m.f(m.g())` and `f(mut m, m.g())` see what `g` did to `m` (it once used a copy made before the
/// arguments ran and lost their changes, 5.9g2: two SPIR-V instructions got one id): the same output on every backend,
/// and the output that rule gives.
#[test]
fn a_changing_method_takes_its_receiver_after_its_arguments() {
    let want = include_str!("standalone/mut_receiver_late.out").replace("\r\n", "\n");
    let dir = common::scratch("mut-receiver-late");
    std::fs::write(dir.join("p.sq"), include_str!("standalone/mut_receiver_late.sq")).unwrap();
    let wasm = wasm_runtime();
    let all = run_all(&dir, &wasm, qemu_aarch64());
    let _ = std::fs::remove_dir_all(&dir);
    assert!(all.len() >= 4, "{all:?}");
    assert!(wasm.is_none() || all.iter().any(|r| r.0 == "wasm"), "wasm did not run: {all:?}");
    for (name, r) in &all {
        match r {
            Ok(o) => assert_eq!((o.status, o.stdout.as_str()), (0, want.as_str()), "{name}"),
            Err(e) => panic!("{name}: {e}"),
        }
    }
}
