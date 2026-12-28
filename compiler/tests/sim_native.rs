//! 7.8a: `--sim` for native programs, wasm programs, and `siq test --sim --native`.
//! Same seed -> same run; trace hash must equal the interpreter's.

mod common;

use common::{Out, root, siq_in};
use std::path::{Path, PathBuf};
use std::process::Command;

fn sim_dir() -> PathBuf {
    root().join("compiler").join("tests").join("sim")
}

fn examples_sim() -> PathBuf {
    root().join("examples").join("sim")
}

fn wasm_runner() -> Option<Vec<String>> {
    if let Ok(cmd) = std::env::var("SIQOD_WASMTIME") {
        return Some(cmd.split_whitespace().map(String::from).collect());
    }
    let works = |cmd: &str| Command::new(cmd).arg("--version").output().is_ok_and(|o| o.status.success());
    if works("wasmtime") {
        return Some(
            ["wasmtime", "-W", "max-wasm-stack=67108864", "--env", "SIQ_SIM_SEED", "--env", "SIQ_SIM_CLEAN", "--env", "SIQ_SIM_RACE", "--env", "SIQ_SIM_REPORT"]
                .map(String::from)
                .to_vec(),
        );
    }
    if works("node") {
        let script = root().join("compiler/tests/wasm_node.mjs");
        return Some(vec!["node".into(), "--no-warnings".into(), script.to_string_lossy().into_owned()]);
    }
    None
}

fn run_cmd(prog: &Path, envs: &[(&str, &str)]) -> Out {
    let mut c = Command::new(prog);
    for (k, v) in envs {
        c.env(k, v);
    }
    let o = c.output().unwrap();
    Out {
        status: o.status.code().unwrap_or(-1),
        stdout: common::text(&o.stdout).replace("\r\n", "\n"),
        stderr: common::text(&o.stderr).replace("\r\n", "\n"),
    }
}

fn run_wasm(module: &Path, envs: &[(&str, &str)]) -> Option<Out> {
    let runner = wasm_runner()?;
    let mut c = Command::new(&runner[0]);
    for a in &runner[1..] {
        c.arg(a);
    }
    c.arg(module);
    for (k, v) in envs {
        c.env(k, v);
    }
    let o = c.output().unwrap();
    Some(Out {
        status: o.status.code().unwrap_or(-1),
        stdout: common::text(&o.stdout).replace("\r\n", "\n"),
        stderr: common::text(&o.stderr).replace("\r\n", "\n"),
    })
}

fn hash_from_json(out: &str) -> String {
    out.split("\"hash\":\"")
        .nth(1)
        .and_then(|s| s.split('"').next())
        .unwrap_or("")
        .to_string()
}

/// Native standalone program exercising tasks, virtual clock (monotonic + wall + sleep),
/// seeded randomness, `fs.memory()`, `net.fake`, `sim.pick`/`sim.chance`, and trace hash.
const NATIVE_PROG: &str = r#"use std.fs
use std.net
use std.rand
use std.sim
use std.task
use std.time

fn hex8(n:Int)->Str{
var t=n.hex()
while t.byte_len()<8{
t="0{t}"
}
t
}
fn hex16(h:Int)->Str{
"{hex8((h>>32)&4294967295)}{hex8(h&4294967295)}"
}

fn work(log:Shared[List[Str]],name:Str,t0:time.Instant)!async!time{
for i in 0..3{
task.yield_now()
task.sleep(3)
let at=time.elapsed(t0).millis()
log.lock(|mut l|l.push("{name}{i}@{at}"))
}
}

fn run_sim()->Str!async!time!fs!net!rand{
let t0=time.now()
let w0=time.unix_millis()
let log:Shared[List[Str]]=Shared.new([])
task.scope(|s|{
for name in["a","b","c"]{
let _h=s.spawn(||work(log,name,t0))
}
})
var faults=""
with fs=fs.memory(){
for i in 0..8{
match fs.write_text("f{i}","hello world"){
ok(_)=>match fs.read_text("f{i}"){
ok(t)=>faults="{faults}{t.byte_len()%10}"
err(_)=>faults="{faults}r"
}
err(_)=>faults="{faults}W"
}
}
}
var calls=""
with net=net.fake([("h:1",|q|"re:{q}")]){
for _i in 0..8{
match net.connect("h",1){
ok(c)=>{
let _w=c.write("hi")
match c.read(){
ok(t)=>calls="{calls}{t.byte_len()}"
err(_)=>calls="{calls}x"
}
}
err(e)=>calls="{calls}{e}"
}
}
}
let r=rand.hex(6)
let picks=[sim.pick(100),sim.pick(100),sim.pick(100)]
let ch=[sim.chance(2),sim.chance(2),sim.chance(2)]
let ms=time.elapsed(t0).millis()
let h=if sim.active(){hex16(sim.draw(-3))}else{"none"}
let ent=if sim.active(){sim.draw(-4)}else{-1}
"{log.get().join(" ")} | {faults} | {calls} | {r} | {picks} | {ch} | active {sim.active()} | faults {sim.faults()} | w0 {w0} | {ms} ms | hash {h} | entries {ent}"
}

fn main(){
print(run_sim())
}

test "check"{
let s=run_sim()
assert false,"OUT:{s}"
}
"#;

/// Wasm-compatible standalone program exercising tasks, channels, select, virtual clock,
/// seeded randomness, `sim.pick`/`sim.chance`, the order of the parts of a `par_map`, and trace hash (no `std.fs` or sockets).
const WASM_PROG: &str = r#"use std.rand
use std.sim
use std.task
use std.time

fn hex8(n:Int)->Str{
var t=n.hex()
while t.byte_len()<8{
t="0{t}"
}
t
}
fn hex16(h:Int)->Str{
"{hex8((h>>32)&4294967295)}{hex8(h&4294967295)}"
}

fn work(log:Shared[List[Str]],name:Str,t0:time.Instant)!async!time{
for i in 0..3{
task.yield_now()
task.sleep(3)
let at=time.elapsed(t0).millis()
log.lock(|mut l|l.push("{name}{i}@{at}"))
}
}

fn run_sim()->Str!async!time!rand{
let t0=time.now()
let w0=time.unix_millis()
let log:Shared[List[Str]]=Shared.new([])
task.scope(|s|{
for name in["a","b","c"]{
let _h=s.spawn(||work(log,name,t0))
}
})
let c1:task.Channel[Int]=task.channel()
let c2:task.Channel[Int]=task.channel()
c1.send(10)
c2.send(20)
let picked=task.select([c1,c2])
let r=rand.hex(6)
let picks=[sim.pick(100),sim.pick(100),sim.pick(100)]
let ch=[sim.chance(2),sim.chance(2),sim.chance(2)]
let parts:Shared[List[Int]]=Shared.new([])
let _d=(0..6).par_map(|i|{
parts.lock(|mut l|l.push(i))
i
})
let ms=time.elapsed(t0).millis()
let h=if sim.active(){hex16(sim.draw(-3))}else{"none"}
let ent=if sim.active(){sim.draw(-4)}else{-1}
"{log.get().join(" ")} | sel {picked.show()} | {r} | {picks} | {ch} | parts {parts.get()} | active {sim.active()} | faults {sim.faults()} | w0 {w0} | {ms} ms | hash {h} | entries {ent}"
}

fn main(){
print(run_sim())
}

test "check"{
let s=run_sim()
assert false,"OUT:{s}"
}
"#;

#[test]
fn standalone_native_matches_interpreter_output_and_trace_hash() {
    let dir = common::program("sim_nat.sq", NATIVE_PROG);
    let exe = dir.join(if cfg!(windows) { "sim_nat.exe" } else { "sim_nat" });

    let bn = siq_in(&dir, &["build", "sim_nat.sq", "--sim", "--check-leaks", "-o", &exe.to_string_lossy()]);
    assert_eq!(bn.status, 0, "native build failed:\n{}", bn.stderr);

    // Built without `--sim`, a program is never simulated, whatever the environment says.
    let plain = dir.join(if cfg!(windows) { "plain.exe" } else { "plain" });
    let bp = siq_in(&dir, &["build", "sim_nat.sq", "-o", &plain.to_string_lossy()]);
    assert_eq!(bp.status, 0, "plain build failed:\n{}", bp.stderr);
    let p = run_cmd(&plain, &[("SIQ_SIM_SEED", "1")]);
    assert_eq!(p.status, 0, "plain native failed: {}", p.stderr);
    assert!(p.stdout.contains("active false | faults true"), "{}", p.stdout);

    // A `--sim` program without a seed, or with a text that is none, does not run.
    for bad in ["", "abc", "-1", "9223372036854775808"] {
        let r = run_cmd(&exe, &[("SIQ_SIM_SEED", bad)]);
        assert_ne!(r.status, 0, "bad seed `{bad}` ran: {}", r.stdout);
        assert!(r.stderr.contains("SIQ_SIM_SEED"), "{}", r.stderr);
        assert!(r.stdout.is_empty(), "{}", r.stdout);
    }

    // With SIQ_SIM_SEED: native matches interpreter bit-for-bit on output AND trace hash.
    let mut seen = std::collections::BTreeSet::new();
    for seed in ["0", "1", "2", "7", "4611686018427387905"] {
        let interp = siq_in(&dir, &["test", "sim_nat.sq", "--sim", "--seed", seed, "--json"]);
        assert_eq!(interp.status, 1, "interp seed {seed}: {}{}", interp.stdout, interp.stderr);
        let interp_hash = hash_from_json(&interp.stdout);
        assert_eq!(interp_hash.len(), 16, "no interp hash: {}", interp.stdout);

        let interp_human = siq_in(&dir, &["test", "sim_nat.sq", "--sim", "--seed", seed]);
        let interp_line = interp_human
            .stdout
            .lines()
            .find_map(|l| l.split("OUT:").nth(1))
            .unwrap_or_else(|| panic!("no OUT in interp:\n{}", interp_human.stdout))
            .trim()
            .to_string();
        assert!(interp_line.contains(&format!("hash {interp_hash}")), "interp draw(-3) mismatch: {interp_line} vs {interp_hash}");

        let nat1 = run_cmd(&exe, &[("SIQ_SIM_SEED", seed)]);
        assert_eq!(nat1.status, 0, "native seed {seed} failed: {}", nat1.stderr);
        let nat_line = nat1.stdout.trim().to_string();
        assert_eq!(nat_line, interp_line, "native != interpreter for seed {seed}");

        let nat2 = run_cmd(&exe, &[("SIQ_SIM_SEED", seed)]);
        assert_eq!(nat2.stdout.trim(), nat_line, "native did not replay for seed {seed}");

        seen.insert(nat_line);
    }
    assert_eq!(seen.len(), 5, "five seeds should produce five distinct runs");

    // SIQ_SIM_CLEAN=1 disables faults.
    let nat_clean = run_cmd(&exe, &[("SIQ_SIM_SEED", "1"), ("SIQ_SIM_CLEAN", "1")]);
    assert_eq!(nat_clean.status, 0, "{}", nat_clean.stderr);
    assert!(nat_clean.stdout.contains("active true | faults false"), "{}", nat_clean.stdout);
    assert!(nat_clean.stdout.contains("[false, false, false]"), "{}", nat_clean.stdout);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn standalone_wasm_matches_interpreter_and_native_output_and_trace_hash() {
    let dir = common::program("sim_wasm.sq", WASM_PROG);
    let exe = dir.join(if cfg!(windows) { "sim_wasm.exe" } else { "sim_wasm" });
    let wasm = dir.join("sim_wasm.wasm");

    let bn = siq_in(&dir, &["build", "sim_wasm.sq", "--sim", "--check-leaks", "-o", &exe.to_string_lossy()]);
    assert_eq!(bn.status, 0, "native build failed:\n{}", bn.stderr);

    let bw = siq_in(&dir, &["build", "sim_wasm.sq", "--target", "wasm", "--sim", "--check-leaks", "-o", &wasm.to_string_lossy()]);
    assert_eq!(bw.status, 0, "wasm build failed:\n{}", bw.stderr);

    if wasm_runner().is_none() {
        eprintln!("skipping wasm execution: no wasmtime or node on PATH");
        let _ = std::fs::remove_dir_all(&dir);
        return;
    }
    // A `--sim` module without a seed does not run.
    for bad in ["", "abc", "9223372036854775808"] {
        let r = run_wasm(&wasm, &[("SIQ_SIM_SEED", bad)]).unwrap();
        assert_ne!(r.status, 0, "wasm bad seed `{bad}` ran: {}", r.stdout);
        assert!(r.stderr.contains("SIQ_SIM_SEED"), "{}", r.stderr);
    }

    let mut seen = std::collections::BTreeSet::new();
    let mut orders = std::collections::BTreeSet::new();
    for seed in ["0", "1", "2", "7", "4611686018427387905"] {
        let interp_human = siq_in(&dir, &["test", "sim_wasm.sq", "--sim", "--seed", seed]);
        let interp_line = interp_human
            .stdout
            .lines()
            .find_map(|l| l.split("OUT:").nth(1))
            .unwrap_or_else(|| panic!("no OUT in interp:\n{}", interp_human.stdout))
            .trim()
            .to_string();

        let nat = run_cmd(&exe, &[("SIQ_SIM_SEED", seed)]);
        assert_eq!(nat.status, 0, "native seed {seed} failed: {}", nat.stderr);
        assert_eq!(nat.stdout.trim(), interp_line, "native != interpreter for seed {seed}");

        let w1 = run_wasm(&wasm, &[("SIQ_SIM_SEED", seed)]).unwrap();
        assert_eq!(w1.status, 0, "wasm seed {seed} failed: {}", w1.stderr);
        let w_line = w1.stdout.trim().to_string();
        assert_eq!(w_line, interp_line, "wasm != interpreter for seed {seed}");

        let w2 = run_wasm(&wasm, &[("SIQ_SIM_SEED", seed)]).unwrap();
        assert_eq!(w2.stdout.trim(), w_line, "wasm did not replay for seed {seed}");

        orders.insert(w_line.split("| parts ").nth(1).and_then(|l| l.split(" |").next()).expect("the order of the parts").to_string());
        seen.insert(w_line);
    }
    assert!(orders.len() > 1, "every seed ran the parts of par_map in one order: {orders:?}");
    assert_eq!(seen.len(), 5, "five seeds should produce five distinct wasm runs");

    // SIQ_SIM_CLEAN=1 matches native.
    let nat_clean = run_cmd(&exe, &[("SIQ_SIM_SEED", "1"), ("SIQ_SIM_CLEAN", "1")]);
    let w_clean = run_wasm(&wasm, &[("SIQ_SIM_SEED", "1"), ("SIQ_SIM_CLEAN", "1")]).unwrap();
    assert_eq!(w_clean.status, 0, "{}", w_clean.stderr);
    assert_eq!(w_clean.stdout, nat_clean.stdout, "wasm clean != native clean");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn siq_test_sim_native_matches_golden_trace_hashes_and_interpreter() {
    let text = std::fs::read_to_string(sim_dir().join("golden_hashes.txt"))
        .unwrap()
        .replace("\r\n", "\n");
    for line in text.lines() {
        if line.starts_with('#') || line.starts_with("generator ") || line.trim().is_empty() {
            continue;
        }
        let f: Vec<&str> = line.split('|').collect();
        let (file, filter, seed, want) = (f[0], f[1], f[2], f[3]);
        // `task.supervise` needs containment natively, which x86-64 Windows and Linux have.
        if file.ends_with("race_tasks.sq") && !cfg!(all(target_arch = "x86_64", any(windows, target_os = "linux"))) {
            continue;
        }
        let race = f.get(4) == Some(&"race");
        let full = root().join(file);
        let dir = full.parent().unwrap().to_path_buf();
        let name = full.file_name().unwrap().to_string_lossy().into_owned();
        let mut args = vec!["test", &name, "--sim", "--native", "--seed", seed, "--filter", filter, "--json"];
        if race {
            args.push("--sim-race");
        }
        let o = siq_in(&dir, &args);
        assert!(o.status == 0 || o.status == 1, "{file} `{filter}` seed {seed} failed:\n{}{}", o.stdout, o.stderr);
        let got = hash_from_json(&o.stdout);
        assert_eq!(got, want, "native trace hash differs from golden for {file} `{filter}` seed {seed}:\n{}", o.stdout);
    }
}

#[test]
fn siq_test_sim_native_finds_race_replays_and_respects_attributes_and_threads() {
    // 1. Finds race in examples/sim/race.sq and fixed version passes
    let dir = examples_sim();
    let race = "one worker gets the job (look, then write)";
    let o = siq_in(&dir, &["test", "race.sq", "--sim", "--native", "--filter", race]);
    assert_eq!(o.status, 1, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains("simulated with seed "), "{}", o.stdout);
    assert!(o.stdout.contains("left: 2"), "{}", o.stdout);

    let fixed = siq_in(&dir, &["test", "race.sq", "--sim", "--native", "--filter", "one worker gets the job (one step)", "--sim-runs", "20"]);
    assert_eq!(fixed.status, 0, "{}{}", fixed.stdout, fixed.stderr);
    assert!(fixed.stdout.contains("(20 seeds,"), "{}", fixed.stdout);

    // 2. Threads: SIQ_THREADS=4 does not break determinism under --sim --native
    let interp = siq_in(&sim_dir(), &["test", "threads.sq", "--sim", "--seed", "3"]);
    let nat = common::siq_in_env(
        &sim_dir(),
        &["test", "threads.sq", "--sim", "--native", "--seed", "3"],
        "SIQ_THREADS",
        std::ffi::OsStr::new("4"),
    );
    assert_eq!(interp.status, 1, "{}{}", interp.stdout, interp.stderr);
    assert_eq!(nat.status, 1, "{}{}", nat.stdout, nat.stderr);
    let i_line = interp.stdout.lines().find(|l| l.contains("assertion failed: threads ")).unwrap();
    let n_line = nat.stdout.lines().find(|l| l.contains("assertion failed: threads ")).unwrap();
    assert_eq!(n_line, i_line, "native threads trace != interpreter");

    // 3. spawn_thread and job_pool under --sim --native match interpreter
    let det_dir = root().join("compiler").join("tests").join("determinism");
    for file in ["spawn_thread_sim.sq", "job_pool_sim.sq"] {
        let i = siq_in(&det_dir, &["test", file, "--sim", "--seed", "7", "--json"]);
        let n = siq_in(&det_dir, &["test", file, "--sim", "--native", "--seed", "7", "--json"]);
        assert_eq!(i.status, 0, "interp {file}:\n{}{}", i.stdout, i.stderr);
        assert_eq!(n.status, 0, "native {file}:\n{}{}", n.stdout, n.stderr);
        assert_eq!(hash_from_json(&n.stdout), hash_from_json(&i.stdout), "{file} trace hash mismatch");
    }

    // 4. @sim(once), @sim(clean), @sim(off)
    let ctrl = siq_in(&sim_dir(), &["test", "control.sq", "--sim", "--native", "--sim-runs", "5"]);
    assert_eq!(ctrl.status, 0, "{}{}", ctrl.stdout, ctrl.stderr);
    assert!(ctrl.stdout.contains("9 passed, 0 failed, 1 skipped"), "{}", ctrl.stdout);

    // 5. --verify under --sim --native
    let ver = siq_in(&sim_dir(), &["test", "control.sq", "--sim", "--native", "--seed", "7", "--verify"]);
    assert_eq!(ver.status, 0, "{}{}", ver.stdout, ver.stderr);

    // 6. --sim-race under --sim --native matches interpreter trace hash
    let ri = siq_in(&sim_dir(), &["test", "trace.sq", "--sim", "--sim-race", "--seed", "7", "--json"]);
    let rn = siq_in(&sim_dir(), &["test", "trace.sq", "--sim", "--native", "--sim-race", "--seed", "7", "--json"]);
    assert_eq!(ri.status, 1, "{}{}", ri.stdout, ri.stderr);
    assert_eq!(rn.status, 1, "{}{}", rn.stdout, rn.stderr);
    assert_eq!(hash_from_json(&rn.stdout), hash_from_json(&ri.stdout), "native --sim-race trace hash != interpreter");
}

/// A `--sim` program reaches nothing real: the call traps, on the targets that have it.
#[test]
fn a_sim_build_refuses_the_real_world() {
    let cases = [
        ("fs", "use std.fs\n\nfn main(){\nprint(\"{fs.exists(\"x\")}\")\n}\n"),
        ("env", "use std.env\n\nfn main(){\nprint(\"{env.get(\"PATH\").is_some()}\")\n}\n"),
        ("net", "use std.net\n\nfn main(){\nprint(\"{net.connect(\"127.0.0.1\",1).is_ok()}\")\n}\n"),
        ("C library", "extern\"c\"{\nfn rand()->I32\n}\n\nfn main(){\nunsafe{\nprint(\"{rand()}\")\n}\n}\n"),
    ];
    for (what, src) in cases {
        let dir = common::program("real.sq", src);
        let exe = dir.join(if cfg!(windows) { "real.exe" } else { "real" });
        let b = siq_in(&dir, &["build", "real.sq", "--sim", "-o", &exe.to_string_lossy()]);
        assert_eq!(b.status, 0, "{what}: {}", b.stderr);
        let r = run_cmd(&exe, &[("SIQ_SIM_SEED", "1")]);
        assert_ne!(r.status, 0, "{what} ran: {}", r.stdout);
        assert!(r.stderr.contains(&format!("touched the real {what}")), "{what}: {}", r.stderr);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// The flags that replace the set of passes keep `--sim`, whichever side of it they stand: the program is never a plain one.
#[test]
fn no_opt_and_opt_keep_the_simulation() {
    let dir = common::program("sim.sq", "use std.sim\n\nfn main(){\nprint(\"{sim.active()}\")\n}\n");
    for (i, flags) in [["--sim", "--no-opt"], ["--no-opt", "--sim"], ["--sim", "--opt=dce"], ["--opt=none", "--sim"]].iter().enumerate() {
        for target in ["host", "wasm"] {
            let out = dir.join(format!("p{i}-{target}.exe"));
            let out = out.to_string_lossy();
            let mut args = vec!["build", "sim.sq", flags[0], flags[1], "-o", &out];
            if target == "wasm" {
                args.extend(["--target", "wasm"]);
            }
            let b = siq_in(&dir, &args);
            assert_eq!(b.status, 0, "{flags:?} {target}: {}", b.stderr);
            let r = if target == "wasm" {
                match run_wasm(Path::new(&*out), &[("SIQ_SIM_SEED", "1")]) {
                    Some(r) => r,
                    None => continue,
                }
            } else {
                run_cmd(Path::new(&*out), &[("SIQ_SIM_SEED", "1")])
            };
            assert_eq!(r.stdout.trim(), "true", "{flags:?} {target}: {}", r.stderr);
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// `net.fake` waits (`accept`, `read_line`) and held `Shared` locks under `--sim-race`: `std.net` takes the scheduler nowhere while it holds the
/// network's word, and no step is run inside one that holds a lock (interpreter and native, the same trace).
#[test]
fn waits_in_the_fake_network_and_held_locks_survive_overlapping_steps() {
    for native in [false, true] {
        let mut args = vec!["test", "race_fake.sq", "--sim", "--sim-race", "--sim-runs", "300"];
        if native {
            args.push("--native");
        }
        let o = siq_in(&sim_dir(), &args);
        assert_eq!(o.status, 0, "native={native}\n{}{}", o.stdout, o.stderr);
        assert!(o.stdout.contains("3 passed, 0 failed"), "native={native}\n{}", o.stdout);
    }
    for seed in ["1", "3", "4", "7"] {
        let run = |native: bool| {
            let mut args = vec!["test", "race_fake.sq", "--sim", "--sim-race", "--seed", seed, "--json"];
            if native {
                args.push("--native");
            }
            let o = siq_in(&sim_dir(), &args);
            assert_eq!(o.status, 0, "seed {seed} native={native}\n{}{}", o.stdout, o.stderr);
            o.stdout.split("\"hash\":\"").skip(1).map(|p| p.split('"').next().unwrap_or("").to_string()).collect::<Vec<_>>()
        };
        assert_eq!(run(false), run(true), "seed {seed}");
    }
    // A `Shared` lock in a module for wasm (`std.net` does not build there): the same rule.
    let dir = common::program("lock.sq", LOCKS_PROG);
    let wasm = dir.join("lock.wasm");
    let b = siq_in(&dir, &["build", "lock.sq", "--target", "wasm", "--sim", "-o", &wasm.to_string_lossy()]);
    assert_eq!(b.status, 0, "{}{}", b.stdout, b.stderr);
    for seed in ["1", "2", "3", "4", "5", "6"] {
        let Some(r) = run_wasm(&wasm, &[("SIQ_SIM_SEED", seed), ("SIQ_SIM_RACE", "1")]) else {
            eprintln!("no WASI runtime (wasmtime or node): the wasm half is skipped");
            break;
        };
        assert_eq!((r.status, r.stdout.trim()), (0, "30"), "seed {seed}: {}", r.stderr);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// A trap a supervisor keeps releases the locks of its step, and the count of held locks goes with them: steps overlap again, so the lost
/// update of the tasks that follow is found (the same seed in the interpreter and natively).
#[test]
fn steps_overlap_again_after_a_contained_trap() {
    let mut said = vec![];
    for native in [false, true] {
        let mut args = vec!["test", "race_after_trap.sq", "--sim", "--sim-race", "--sim-runs", "200"];
        if native {
            args.push("--native");
        }
        let o = siq_in(&sim_dir(), &args);
        if native && !cfg!(target_arch = "x86_64") {
            // `task.supervise` in a native program is `--contain-traps`, which is x86-64 only.
            assert!(o.status == 2 && o.stderr.contains("E0526"), "{}\n{}", o.stdout, o.stderr);
            eprintln!("skipped the native half: `--contain-traps` is x86-64 only");
            return;
        }
        assert!(o.status != 0 && o.stdout.contains("right: 40"), "native={native}\n{}{}", o.stdout, o.stderr);
        said.push(o.stdout.split("trace ").nth(1).and_then(|p| p.split(')').next()).unwrap_or("").to_string());
    }
    assert_eq!(said[0], said[1]);
}

const LOCKS_PROG: &str = r#"use std.task

fn main()!async{
let n=Shared.new(0)
let ch=task.channel()
task.scope(|s|{
for _k in 0..3{
s.spawn(||{
for _i in 0..5{
n.lock(|mut v|{
let _ok=ch.try_send(v)
v+=1
})
n.update(|v|{
let _open=ch.is_closed()
v+1
})
task.yield_now()
}
})
}
})
print(n.get())
}
"#;

/// Handles of a network for tests used after its block (and tasks still waiting in it) have defined answers: nothing is followed into a
/// network that is gone.
#[test]
fn a_handle_of_a_fake_network_kept_after_its_block_is_not_followed() {
    let want = "0\nerr(Other(9))\nok(())\nok(none)\nnone\naccept: err(Other(9))\nread: ok(none)\ndone\n";
    let o = siq_in(&sim_dir(), &["run", "fake_escape.sq"]);
    assert_eq!((o.status, o.stdout.replace("\r\n", "\n").as_str()), (0, want), "{}", o.stderr);
    let dir = common::scratch("fake_escape");
    let exe = dir.join(if cfg!(windows) { "fake_escape.exe" } else { "fake_escape" });
    let b = siq_in(&sim_dir(), &["build", "fake_escape.sq", "-o", &exe.to_string_lossy()]);
    assert_eq!(b.status, 0, "{}{}", b.stdout, b.stderr);
    let r = run_cmd(&exe, &[]);
    assert_eq!((r.status, r.stdout.as_str()), (0, want), "{}", r.stderr);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A handle of one `net.fake` used while another network is installed is not followed into the newer network's
/// connection or listener of the same number.
#[test]
fn a_handle_of_one_fake_network_does_not_reach_another_network() {
    let want = r#"port 0 7001
accept true
oldwrite true
b ok("B:q")
b2 ok("B:r")
done
"#;
    let o = siq_in(&sim_dir(), &["run", "fake_owner.sq"]);
    assert_eq!((o.status, o.stdout.as_str()), (0, want), "{}", o.stderr);
    let dir = common::scratch("fake_owner_net");
    let exe = dir.join(if cfg!(windows) { "fake_owner.exe" } else { "fake_owner" });
    let b = siq_in(&sim_dir(), &["build", "fake_owner.sq", "-o", &exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(b.status, 0, "{}{}", b.stdout, b.stderr);
    let r = run_cmd(&exe, &[]);
    assert_eq!((r.status, r.stdout.as_str()), (0, want), "{}", r.stderr);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The same for a network installed inside another, and a `close` made under the inner one does not stand for the close.
#[test]
fn a_handle_of_an_outer_fake_network_does_not_reach_an_inner_one() {
    let want = "outer accepts inner: false\ninner reads ok(some(\"x\"))\nouter reads ok(some(\"y\"))\nend seen ok(none)\nclosed listener refuses true\n";
    let o = siq_in(&sim_dir(), &["run", "fake_nested.sq"]);
    assert_eq!((o.status, o.stdout.as_str()), (0, want), "{}", o.stderr);
}

/// In a module for wasm the word of `io`'s fake and the cancel flag of the tasks were one: cancelling a task dropped `with io = ..`, and
/// the program read the real standard input.
#[test]
fn cancelling_a_task_in_wasm_keeps_the_fake_input() {
    let src = "use std.task\n\nfn main()!async!stdio{\nwith io=io.input(\"first\\nsecond\\n\"){\ntask.scope(|s|{\nlet h=s.spawn(||{\ntask.sleep(1000)\n})\ntask.yield_now()\nh.cancel()\n})\nprint(io.read_line().show())\nprint(io.read_line().show())\n}\n}\n";
    let dir = common::program("wio.sq", src);
    let wasm = dir.join("wio.wasm");
    let b = siq_in(&dir, &["build", "wio.sq", "--target", "wasm", "-o", &wasm.to_string_lossy()]);
    assert_eq!(b.status, 0, "{}{}", b.stdout, b.stderr);
    match run_wasm(&wasm, &[]) {
        Some(r) => assert_eq!((r.status, r.stdout.as_str()), (0, "some(\"first\")\nsome(\"second\")\n"), "{}", r.stderr),
        None => eprintln!("no WASI runtime (wasmtime or node): skipped"),
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The draws, the clock and the hash are the words of the simulation and nobody else's: a run that gives back blocks of more than 64 KiB (the allocator keeps
/// their addresses, which differ from run to run) is the same run every time, and the interpreter's.
#[test]
fn blocks_given_back_change_no_draw_of_a_simulated_run() {
    let dir = common::scratch("sim-native-blocks");
    let src = "use std.sim\ntest \"blocks\" {\n    var seen: List[Int] = []\n    for k in 1..6 {\n        let t = \"d\".repeat(6000 * k)\n        seen.push(sim.draw(1000000) + t.byte_len())\n    }\n    print(seen)\n    assert seen.len() == 5\n}\n";
    std::fs::write(dir.join("t.sq"), src).unwrap();
    let line = |args: &[&str]| -> (String, String) {
        let o = siq_in(&dir, args);
        let all = format!("{}{}", o.stdout, o.stderr);
        assert_eq!(o.status, 0, "{all}");
        let trace = all.split("trace ").nth(1).unwrap_or_else(|| panic!("no trace in {all}")).chars().take(16).collect();
        (trace, all.lines().find(|l| l.trim_start().starts_with('[')).unwrap_or_else(|| panic!("no output in {all}")).trim().to_string())
    };
    for seed in ["1", "5", "42"] {
        let want = line(&["test", "--sim", "--seed", seed, "--show-output", "t.sq"]);
        for _ in 0..3 {
            assert_eq!(line(&["test", "--sim", "--native", "--seed", seed, "--show-output", "t.sq"]), want, "seed {seed}");
        }
    }
}

#[test]
fn the_power_loss_tests_run_natively_as_they_do_interpreted() {
    let traces = |native: bool| -> Vec<String> {
        let mut args = vec!["test", "--sim", "--seed", "5", "power.sq"];
        if native {
            args.insert(2, "--native");
        }
        let o = siq_in(&sim_dir(), &args);
        assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
        format!("{}{}", o.stdout, o.stderr).split("trace ").skip(1).map(|t| t.chars().take(16).collect()).collect()
    };
    let want = traces(false);
    assert!(want.len() >= 6, "{want:?}");
    for _ in 0..3 {
        assert_eq!(traces(true), want);
    }
}

/// An address is a number that a program can print or order by: in a simulated run it is the same in every run.
#[cfg(any(windows, target_os = "linux"))]
#[test]
fn an_address_is_the_same_in_every_run_of_a_simulation() {
    let dir = common::scratch("sim-native-addr");
    let src = "fn main() !unsafe {\n    unsafe {\n        let small: Ptr[Int] = Ptr.alloc(1)\n        let big: Ptr[Int] = Ptr.alloc(100000)\n        big.free()\n        let bigger: Ptr[Int] = Ptr.alloc(3000000)\n        var xs = [1]\n        for i in 0..200000 {\n            xs.push(i)\n        }\n        let last: Ptr[Int] = Ptr.alloc(50000)\n        print(\"{small.addr()} {big.addr()} {bigger.addr()} {last.addr()} {xs.len()}\")\n    }\n}\n";
    std::fs::write(dir.join("a.sq"), src).unwrap();
    let o = siq_in(&dir, &["build", "--sim", "a.sq", "-o", "a.exe"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    let run = || run_cmd(&dir.join("a.exe"), &[("SIQ_SIM_SEED", "42")]);
    let first = run();
    assert_eq!(first.status, 0, "{}", first.stderr);
    let words: Vec<i64> = first.stdout.split_whitespace().map(|w| w.parse().unwrap()).collect();
    assert!(words[..4].iter().all(|a| a % 16 == 0 && *a > 0), "{words:?}");
    for _ in 0..4 {
        assert_eq!(run().stdout, first.stdout);
    }
}

/// `SIQ_SIM_REPORT=1` writes the trace hash as the last line of standard error, in a native program and in a wasm module, however the program ends: `main` returns, a trap, `proc.exit`,
/// a program that draws nothing. Without the variable nothing is written.
#[test]
fn the_report_of_the_trace_is_the_same_natively_and_in_wasm() {
    let cases = [
        ("end", 0, "use std.rand\n\nfn main() !rand {\n    print(rand.int(0, 1000))\n}\n"),
        ("trap", 101, "use std.rand\n\nfn main() !rand {\n    let xs = [1]\n    print(xs[rand.int(5, 9)])\n}\n"),
        ("exit", 3, "use std.proc\nuse std.rand\n\nfn main() !rand !proc {\n    print(rand.int(0, 1000))\n    proc.exit(3)\n}\n"),
        ("no draw", 0, "fn main() {\n    print(1)\n}\n"),
    ];
    let trace = |o: &Out| o.stderr.lines().last().and_then(|l| l.strip_prefix("__siq_sim_trace__ ")).unwrap_or("").to_string();
    for (what, status, src) in cases {
        let dir = common::program("p.sq", src);
        let exe = dir.join("p.exe");
        let module = dir.join("p.wasm");
        for (out, target) in [(&exe, "host"), (&module, "wasm")] {
            let out = out.to_string_lossy();
            let mut args = vec!["build", "p.sq", "--sim", "-o", &out];
            if target == "wasm" {
                args.extend(["--target", "wasm"]);
            }
            let b = siq_in(&dir, &args);
            assert_eq!(b.status, 0, "{what} {target}: {}", b.stderr);
        }
        let env = [("SIQ_SIM_SEED", "42"), ("SIQ_SIM_REPORT", "1")];
        let n = run_cmd(&exe, &env);
        assert_eq!(n.status, status, "{what}: {}", n.stderr);
        let want = trace(&n);
        assert!(want.len() == 16 && want.bytes().all(|b| b.is_ascii_hexdigit()), "{what}: {}", n.stderr);
        if let Some(w) = run_wasm(&module, &env) {
            assert_eq!((w.status, &w.stdout, trace(&w)), (status, &n.stdout, want), "{what}: {}", w.stderr);
            let quiet = run_wasm(&module, &env[..1]).unwrap();
            assert!(!quiet.stderr.contains("__siq_sim_trace__"), "{what}: {}", quiet.stderr);
            // No seed: the message, once, and no report of a run that did not start.
            let none = run_wasm(&module, &env[1..]).unwrap();
            assert_eq!(none.status, 101, "{what}: {}", none.stderr);
            assert!(none.stdout.is_empty() && none.stderr.matches("needs SIQ_SIM_SEED").count() == 1 && !none.stderr.contains("__siq_sim_trace__"), "{what}: {}", none.stderr);
        }
        assert!(!run_cmd(&exe, &env[..1]).stderr.contains("__siq_sim_trace__"), "{what}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// The tests of `lock_order.sq` give the verdict of the interpreter under `--sim --native` as well, with and without `--sim-race`: a native program has no check of the order of locks, so a seed
/// in which a `Shared` was taken while another was held is run again by the interpreter.
#[test]
fn locks_in_opposite_orders_fail_natively_too() {
    let mut src = std::fs::read_to_string(sim_dir().join("lock_order.sq")).unwrap().replace("\r\n", "\n");
    if !cfg!(target_arch = "x86_64") {
        // `task.supervise` in a native program is `--contain-traps`, which is x86-64 only: a file with it does not build here (E0526).
        eprintln!("skipped the test with a supervisor: `--contain-traps` is x86-64 only");
        let at = src.find("test \"a supervisor does not keep the report\"").unwrap();
        let end = at + src[at..].find("\n}\n").unwrap() + 3;
        src.replace_range(at..end, "");
        assert!(!src.contains("task.supervise"));
    }
    let dir = common::program("lock_order.sq", &src);
    // The verdict of each test (its name, whether it passed) and the first line of what it failed with.
    let verdicts = |args: &[&str]| {
        let mut all = vec!["test", "lock_order.sq", "--sim", "--seed", "1"];
        all.extend(args);
        let o = siq_in(&dir, &all);
        let v: Vec<String> = o
            .stdout
            .lines()
            .filter(|l| l.starts_with("ok ") || l.starts_with("FAIL "))
            .map(|l| if l.starts_with("ok ") { l.split('(').next().unwrap().trim().to_string() } else { l.to_string() })
            .collect();
        assert!(v.len() > 5, "{}{}", o.stdout, o.stderr);
        v
    };
    for race in [&[][..], &["--sim-race"][..]] {
        let interp = verdicts(race);
        let native = verdicts(&[&["--native"][..], race].concat());
        assert_eq!(native, interp, "{race:?}");
        assert!(native.iter().any(|l| l.contains("\"inversion between two tasks\": lock order:")), "{native:?}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// A simulated test that reaches a program, a signal or a device ends with the same words on the interpreter, natively and in wasm. `std.proc` answered `Unsupported` in the interpreter (which has
/// no system to start a program on), so a test that expected the `err` passed there and failed natively.
#[test]
fn a_test_that_reaches_proc_or_a_device_fails_alike() {
    let cases = [
        ("proc.run(\"x\", []).is_err()", "proc", "real proc: proc.run(\"x\")"),
        ("proc.command(\"x\").output().is_err()", "proc", "real proc: proc.command(\"x\")"),
        ("proc.command(\"x\").status().is_err()", "proc", "real proc: proc.command(\"x\")"),
        ("proc.command(\"x\").spawn().is_err()", "proc", "real proc: proc.spawn(\"x\")"),
        ("proc.signals().is_err()", "proc", "real proc: proc.signals()"),
        ("window.screen_size().0 == 0", "window", "real screen: window.screen_size()"),
        ("audio_win.open().is_err()", "audio_win", "real sound device: audio_win.open()"),
    ];
    for (call, module, words) in cases {
        let words = format!("simulated test touched the {words}");
        let dir = common::program("p.sq", &format!("use std.{module}\n\ntest \"t\" {{\n    assert {call}\n}}\n"));
        for way in [&[][..], &["--native"][..]] {
            let o = siq_in(&dir, &[&["test", "p.sq", "--sim", "--seed", "1"][..], way].concat());
            assert_eq!(o.status, 1, "{call} {way:?}: {}{}", o.stdout, o.stderr);
            assert!(o.stdout.contains(&words), "{call} {way:?}: {}{}", o.stdout, o.stderr);
        }
        // `--sim-allow proc` leaves the answer of the interpreter; nothing allows a device.
        let o = siq_in(&dir, &["test", "p.sq", "--sim", "--seed", "1", "--sim-allow", "fs,net,env,proc"]);
        assert_eq!(o.stdout.contains(&words), module != "proc", "{call}: {}{}", o.stdout, o.stderr);
        let _ = std::fs::remove_dir_all(&dir);
    }
    // The fakes stay usable, and a module of wasm says the same.
    let dir = common::program(
        "p.sq",
        "use std.proc\n\nfn main() {\n    print(proc.run(\"x\", []).is_err())\n}\n\ntest \"fake\" {\n    let c = proc.Child.fake().says(\"a\").exits(1)\n    assert c.wait().unwrap().status == 1\n}\n",
    );
    for way in [&[][..], &["--native"][..]] {
        let o = siq_in(&dir, &[&["test", "p.sq", "--sim", "--seed", "1"][..], way].concat());
        assert_eq!(o.status, 0, "{way:?}: {}{}", o.stdout, o.stderr);
    }
    let module = dir.join("p.wasm");
    let b = siq_in(&dir, &["build", "p.sq", "--sim", "--target", "wasm", "-o", &module.to_string_lossy()]);
    assert_eq!(b.status, 0, "{}", b.stderr);
    if let Some(w) = run_wasm(&module, &[("SIQ_SIM_SEED", "1")]) {
        assert_eq!(w.status, 101, "{}{}", w.stdout, w.stderr);
        assert!(w.stderr.contains("simulated test touched the real proc: proc.run(\"x\")"), "{}", w.stderr);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// One seed is one trace: every file of this directory, twice on the interpreter and twice natively (each time built and run anew), plain and with `--sim-race`, has the same hash
/// and the same verdict for each of its tests. What is not of the seed (an address, the time, a thread, what the allocator keeps) shows here as a hash that moves.
#[test]
fn every_simulated_test_has_one_trace_hash_however_often_and_wherever_it_runs() {
    let mut files: Vec<String> = std::fs::read_dir(sim_dir()).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).filter(|n| n.ends_with(".sq")).collect();
    files.sort();
    let jobs: Vec<(String, bool)> = files.iter().flat_map(|f| [(f.clone(), false), (f.clone(), true)]).collect();
    // The results of one run: `test name`, verdict and hash of each test, as the JSON has them.
    let run = |file: &str, race: bool, native: bool| -> Vec<(String, bool, String)> {
        let mut args = vec!["test", file, "--sim", "--seed", "5", "--json"];
        if race {
            args.push("--sim-race");
        }
        if native {
            args.push("--native");
        }
        let o = siq_in(&sim_dir(), &args);
        assert!(o.status == 0 || o.status == 1, "{args:?}: {}{}", o.stdout, o.stderr);
        let text = |part: &str, key: &str| part.split(&format!("\"{key}\":\"")).nth(1).and_then(|s| s.split("\",").next()).unwrap_or("").to_string();
        o.stdout.split("{\"file\":").skip(1).map(|t| (text(t, "test"), t.contains("\"ok\":true"), text(t, "hash"))).collect()
    };
    let bad: Vec<String> = common::parallel(&jobs, |(file, race)| {
        // `task.supervise` needs containment natively, which x86-64 Windows and Linux have.
        let supervises = std::fs::read_to_string(sim_dir().join(file)).unwrap().contains("supervise");
        let natively = !supervises || cfg!(all(target_arch = "x86_64", any(windows, target_os = "linux")));
        let first = run(file, *race, false);
        let mut out = Vec::new();
        for native in [false, true, true] {
            if native && !natively {
                continue;
            }
            let next = run(file, *race, native);
            if next != first {
                out.push(format!("{file} race={race} native={native}:\n  {first:?}\n  {next:?}"));
            }
        }
        if first.iter().any(|t| t.2.len() != 16 && !t.2.is_empty()) {
            out.push(format!("{file}: no hash in {first:?}"));
        }
        out
    })
    .into_iter()
    .flatten()
    .collect();
    assert!(files.len() >= 28, "{files:?}");
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// The same in wasm, for the tests that need no files and no sockets: each as the `main` of a module built with `--sim`, run twice, has the interpreter's trace hash.
#[test]
fn a_test_as_a_wasm_module_has_the_trace_hash_of_the_interpreter() {
    if wasm_runner().is_none() {
        eprintln!("no WASI runtime (wasmtime or node): skipped");
        return;
    }
    let cases = [
        ("broadcast.sq", ""),
        ("fixed_clock.sq", ""),
        ("par_order.sq", ""),
        ("select_order.sq", ""),
        ("threads.sq", ""),
        // (a wake for a wait that is over called a function that is not there)
        ("late_wake.sq", "named: "),
    ];
    let bad: Vec<String> = common::parallel(&cases, |(file, only)| {
        let text = std::fs::read_to_string(sim_dir().join(file)).unwrap().replace("\r\n", "\n").replace("fn main()", "fn own_main()");
        let dir = common::scratch(&format!("sim-wasm-{}", file.trim_end_matches(".sq")));
        let mut out = Vec::new();
        let mut n = 0;
        for (at, _) in text.match_indices("\ntest") {
            // `test "name" {` or `test"name"{`, as the formatter or a person wrote it.
            let head = text[at + 5..].trim_start();
            let Some(rest) = head.strip_prefix('"') else { continue };
            let name = &rest[..rest.find('"').unwrap()];
            if !name.starts_with(only) || text[..at].ends_with(')') {
                continue;
            }
            n += 1;
            let body = &rest[rest.find('{').unwrap()..];
            std::fs::write(dir.join("m.sq"), format!("{}\nfn main(){body}", &text[..at])).unwrap();
            let wasm = dir.join("m.wasm");
            let b = siq_in(&dir, &["build", "m.sq", "--target", "wasm", "--sim", "-o", &wasm.to_string_lossy()]);
            assert_eq!(b.status, 0, "{file} `{name}`: {}{}", b.stdout, b.stderr);
            for (race, seed) in [("0", "5"), ("1", "5"), ("1", "13")] {
                let mut args = vec!["test", *file, "--sim", "--seed", seed, "--filter", name, "--json"];
                if race == "1" {
                    args.push("--sim-race");
                }
                let i = siq_in(&sim_dir(), &args);
                let want = hash_from_json(&i.stdout);
                assert_eq!(want.len(), 16, "{file} `{name}`: {}{}", i.stdout, i.stderr);
                for _ in 0..2 {
                    let r = run_wasm(&wasm, &[("SIQ_SIM_SEED", seed), ("SIQ_SIM_RACE", race), ("SIQ_SIM_REPORT", "1")]).unwrap();
                    let got = r.stderr.split("__siq_sim_trace__ ").nth(1).map_or("", |t| t.get(..16).unwrap_or(t));
                    if got != want {
                        out.push(format!("{file} `{name}` seed {seed} race {race}: {got} is not {want}: {}", r.stderr));
                    }
                }
            }
        }
        assert!(n > 0, "{file} has no test");
        let _ = std::fs::remove_dir_all(&dir);
        out
    })
    .into_iter()
    .flatten()
    .collect();
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}
