//! 9.895: what a program does when there really is no memory. A list built with `List.try_with_capacity`, `List.try_push` and `List.try_extend` gets `AllocErr.OutOfMemory`
//! as a value (never a trap), goes on, and can use what it gives back; every other allocation ends in the one report `error: out of memory`, status 101; and a trap that happens
//! while there is no memory keeps its own message. The machine is never filled: `SIQ_HEAP_LIMIT` builds a program with a heap limit of a few mebibytes, `ulimit -v` and a wasm
//! memory of a fixed size make the system itself refuse, and the bare-metal programs have a small `@arena`.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

/// One program; the first argument is the case. `exhaust` takes all there is, in blocks of 8 MiB down to 8 bytes.
const SOURCE: &str = r#"use std.io
use std.env
use std.task
struct P {
    a: Int
    b: Int
}
fn exhaust() -> List[List[Int]] !nopanic {
    var keep: List[List[Int]] = []
    var k = 1048576
    while k >= 1 {
        var more = true
        while more {
            let r: Res[List[Int], AllocErr] = List.try_with_capacity(k)
            match r {
                ok(x) => {
                    match keep.try_push(own x) {
                        ok(_) => {}
                        err(_) => more = false
                    }
                }
                err(_) => more = false
            }
        }
        k = k >> 1
    }
    keep
}
fn fill_ints() -> Res[List[Int], AllocErr] !nopanic {
    var xs: List[Int] = List.try_with_capacity(1)?
    var i = 0
    while i < 1073741824 {
        match xs.try_push(own i.wrap_add(0)) {
            ok(_) => {}
            err(e) => return if xs.len() == i { ok(xs) } else { err(e) }
        }
        i = i.wrap_add(1)
    }
    ok(xs)
}
fn first(n: Int) -> Res[Int, AllocErr] !nopanic {
    let xs: List[Int] = List.try_with_capacity(n)?
    ok(xs.len())
}
fn counted(xs: List[Int]) -> Bool {
    var i = 0
    for x in xs {
        if x != i {
            return false
        }
        i += 1
    }
    true
}
fn filled(n: Int, x: Int) -> List[Int] {
    var xs: List[Int] = List.with_capacity(n)
    for _i in 0..n {
        xs.push(x)
    }
    xs
}
fn texts() -> Int {
    var xs: List[Str] = []
    while true {
        xs.push("item {xs.len()}")
    }
    xs.len()
}
fn blocks(words: Int) -> Int {
    var keep: List[List[Int]] = List.with_capacity(8000)
    while true {
        let r: Res[List[Int], AllocErr] = List.try_with_capacity(words)
        match r {
            ok(x) => keep.push(x)
            err(_) => return keep.len()
        }
    }
    0
}
// `n` times 400 texts, all alive together; no list of them is longer than the blocks that were given back.
fn names(n: Int) -> Int {
    if n == 0 {
        return 0
    }
    var xs: List[Str] = List.with_capacity(400)
    for i in 0..400 {
        xs.push("item {i}")
    }
    let more = names(n - 1)
    xs.len() + more
}
fn afterwards() -> Str {
    var xs: List[Str] = []
    for i in 0..10000 {
        xs.push("item {i}")
    }
    "{xs.len()} {xs[9999]}"
}
pub fn main() !io !env !async {
    let args = env.args()
    let what = args[0]
    let n = args[1].int()
    if what == "refused" {
        var no = 0
        for _i in 0..1000 {
            if first(n) == err(AllocErr.OutOfMemory) {
                no += 1
            }
        }
        io.print("{no} {first(100).show()} {afterwards()}")
    } else if what == "push" {
        for _i in 0..3 {
            let xs = fill_ints().unwrap()
            io.print("{xs.len() > 1000} {counted(xs)}")
        }
        io.print(afterwards())
    } else if what == "extend" {
        var xs = [1, 2, 3]
        let more = filled(10000, 7)
        var rounds = 0
        while xs.try_extend(more).is_ok() {
            rounds += 1
        }
        io.print("{rounds > 3} {xs.len() == 3 + 10000 * rounds} {xs[0]} {xs[xs.len() - 1]}")
    } else if what == "flat" {
        var xs: List[P] = []
        var i = 0
        while xs.try_push(own P { a: i, b: -i }).is_ok() {
            i += 1
        }
        io.print("{i > 1000} {xs.len() == i} {xs[i - 1].a == i - 1} {xs[i - 1].b == 1 - i}")
    } else if what == "shared" {
        var xs = filled(n, 5)
        let ys = xs
        let r = xs.try_push(own 6)
        io.print("{r.show()} {xs.len() == n} {ys.len() == n}")
    } else if what == "full" {
        var given = ["a", "b"]
        let kept = exhaust()
        var no = 0
        for _i in 0..100000 {
            if first(100000) == err(AllocErr.OutOfMemory) {
                no += 1
            }
        }
        var refused = 0
        for _i in 0..100000 {
            match given.try_push(own "c") {
                ok(_) => {}
                err(_) => refused += 1
            }
        }
        let same = given.len() + refused == 100002
        let some_kept = kept.len() > 3
        keep_until(kept)
        io.print("{no} {same} {refused > 0} {some_kept} {afterwards()}")
    } else if what == "trap" {
        let xs = [1, 2, 3]
        let kept = exhaust()
        io.print("{xs[n]}{kept.len()}")
    } else if what == "drain" {
        var small: List[List[Int]] = List.with_capacity(4000)
        let kept = exhaust()
        for i in 0..n {
            small.push([i])
        }
        io.print("drained")
        io.print("{small[4000 + kept.len() - kept.len()].len()}")
    } else if what == "texts" {
        io.print("{texts()}")
    } else if what == "append" {
        var s = "x"
        while s.byte_len() > n {
            s += "0123456789abcdef"
        }
        io.print(s)
    } else if what == "large" {
        var keep: List[List[Int]] = []
        while true {
            var x: List[Int] = List.with_capacity(131072)
            x.push(1)
            keep.push(x)
        }
        io.print("{keep.len()}")
    } else if what == "cached" {
        // Freed blocks that the allocator keeps for the next request of their size are given to a request of another size.
        for k in 0..8 {
            let xs = filled(150000 + 40000 * k, k)
            if xs.len() < 0 {
                io.print("no")
            }
        }
        let big = filled(n, 1)
        io.print("{big.len() == n}")
    } else if what == "reuse" {
        // Small objects get the place of a large block that was given back.
        let big = filled(2500000, 1)
        let k = big.len()
        var xs: List[Str] = []
        for i in 0..n {
            xs.push("item {i}")
        }
        io.print("{k} {xs.len()}")
    } else if what == "classes" {
        // All the memory in blocks of 8 KiB that were given back: small objects get their place.
        let k = blocks(1000)
        io.print("{k > 1000} {names(n)}")
    } else if what == "given" {
        // The same on other threads: the blocks that one gave back are there for all.
        let k = blocks(1000)
        let r = [1, 2, 3, 4, 5, 6, 7, 8].par_map(|i| names(n) + i - i)
        io.print("{k > 1000} {r}")
    } else if what == "threads" {
        // The eight threads start together, each with a chunk of its own: what a thread needs to begin is an ordinary allocation.
        let here: Atomic[Int] = Atomic.new(0)
        let r = [1, 2, 3, 4, 5, 6, 7, 8].par_map(|i| {
            let name = "thread {i}"
            let _n = here.add(name.byte_len() / 8)
            while here.load() < 8 {
            }
            let xs = fill_ints().unwrap()
            counted(xs)
        })
        io.print("{r.all(|x| x)} {afterwards()}")
    } else if what == "beside" {
        let r = [1, 2, 3, 4, 5, 6, 7, 8].par_map(|i| {
            if i % 2 == 0 {
                var no = 0
                for _k in 0..20000 {
                    if first(n) == err(AllocErr.OutOfMemory) {
                        no += 1
                    }
                }
                no == 20000
            } else {
                var good = true
                for _k in 0..20 {
                    good = good and afterwards() == "10000 item 9999"
                }
                good
            }
        })
        io.print("{r.all(|x| x)}")
    } else if what == "par" {
        let r = [1, 2, 3, 4, 5, 6, 7, 8].par_map(|i| if i == 5 { texts() } else { i })
        io.print("{r}")
    }
}
fn keep_until(xs: List[List[Int]]) {
    if xs.len() < 0 {
        panic("no")
    }
}
"#;

const TOO_MUCH: &str = "error: out of memory";

/// `what`, its number, and what the program prints; or the trap it ends with.
const CASES: [(&str, i64, Result<&str, &str>); 19] = [
    ("refused", 1 << 35, Ok("1000 ok(0) 10000 item 9999")),
    ("refused", 1 << 39, Ok("1000 ok(0) 10000 item 9999")),
    ("refused", (1 << 40) - 1, Ok("1000 ok(0) 10000 item 9999")),
    ("refused", 1 << 22, Ok("1000 ok(0) 10000 item 9999")),
    ("push", 0, Ok("true true\ntrue true\ntrue true\n10000 item 9999")),
    ("extend", 0, Ok("true true 1 7")),
    ("flat", 0, Ok("true true true true")),
    ("shared", 2_500_000, Ok("err(OutOfMemory) true true")),
    ("full", 0, Ok("100000 true true true 10000 item 9999")),
    ("trap", 7, Err("error: index 7 out of bounds for length 3")),
    ("texts", 0, Err(TOO_MUCH)),
    ("append", 0, Err(TOO_MUCH)),
    ("large", 0, Err(TOO_MUCH)),
    ("cached", 3_400_000, Ok("true")),
    ("reuse", 200_000, Ok("2500000 200000")),
    ("classes", 400, Ok("true 160000")),
    ("given", 40, Ok("true [16000, 16000, 16000, 16000, 16000, 16000, 16000, 16000]")),
    ("beside", 1 << 22, Ok("true")),
    ("par", 0, Err(TOO_MUCH)),
];

/// The bytes a program may take: 32 MiB.
const LIMIT: &str = "33554432";

fn build(dir: &Path, target: &str, out: &str, limit: Option<&str>, flags: &[&str]) -> PathBuf {
    std::fs::write(dir.join("oom.sq"), SOURCE).unwrap();
    let mut args = vec!["build", "oom.sq", "--target", target, "-o", out];
    args.extend(flags);
    let o = match limit {
        Some(l) => common::siq_in_env(dir, &args, "SIQ_HEAP_LIMIT", l.as_ref()),
        None => common::siq_in(dir, &args),
    };
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    dir.join(out)
}

fn expect(who: &str, what: &str, n: i64, want: Result<&str, &str>, mut c: Command) {
    let r = common::run_watched(&mut c, None).unwrap_or_else(|e| panic!("{who}: {what}({n}): {e}"));
    assert!(!r.timed_out, "{who}: {what}({n}) does not end\n{}", r.describe());
    check(who, what, n, want, common::out_of(r.output));
}

fn check(who: &str, what: &str, n: i64, want: Result<&str, &str>, o: common::Out) {
    let (out, err) = (o.stdout.replace("\r\n", "\n"), o.stderr.replace("\r\n", "\n"));
    match want {
        Ok(text) => assert_eq!((out.trim(), o.status), (text, 0), "{who}: {what}({n})\n{err}"),
        Err(line) => {
            assert_eq!((err.lines().next(), o.status), (Some(line), 101), "{who}: {what}({n})\n{out}\n{err}");
            assert_eq!(err.matches("error: ").count(), 1, "{who}: {what}({n}): one report\n{err}");
        }
    }
}

/// Every case, and all threads running out at the same time, again and again.
fn all(who: &str, threads: bool, run: impl Fn(&str, i64) -> Command) {
    for (what, n, want) in CASES {
        if threads || !matches!(what, "beside" | "par" | "given") {
            expect(who, what, n, want, run(what, n));
        }
    }
    if threads {
        for _ in 0..10 {
            expect(who, "threads", 0, Ok("true 10000 item 9999"), run("threads", 0));
        }
    }
}

/// The report of a trap takes no memory: the program first uses up the small objects that the fallible functions left, `n` of them. The most that fit leave no room for the text of
/// the message, and the trap still says what it is.
fn drained(who: &str, run: impl Fn(&str, i64) -> Command) {
    let ends = |n: i64| {
        let o = common::out_of(common::run_watched(&mut run("drain", n), None).unwrap().output);
        assert_eq!(o.status, 101, "{who}: drain({n})\n{}{}", o.stdout, o.stderr);
        let line = o.stderr.lines().next().unwrap_or("").to_string();
        if o.stdout.trim() == "drained" {
            assert_eq!(line, format!("error: index 4000 out of bounds for length {n}"), "{who}: drain({n})");
            true
        } else {
            assert_eq!(line, TOO_MUCH, "{who}: drain({n})");
            false
        }
    };
    let (mut fits, mut not) = (0, 3000);
    assert!(ends(fits) && !ends(not), "{who}: the small objects do not run out");
    while not - fits > 1 {
        let n = (fits + not) / 2;
        if ends(n) {
            fits = n;
        } else {
            not = n;
        }
    }
    // A refusal leaves 16 KiB for small objects, whatever was granted before it; one here takes 64 bytes.
    assert!(fits > 200, "{who}: {fits} small objects were left");
}

fn command(exe: &Path, what: &str, n: i64) -> Command {
    let mut c = Command::new(exe);
    c.args([what, &n.to_string()]).env("SIQ_THREADS", "8");
    c
}

#[test]
fn a_native_program_at_its_heap_limit() {
    let dir = common::scratch("oom_native");
    let exe = build(&dir, common::host_target(), "oom.exe", Some(LIMIT), &[]);
    all("native", true, |what, n| command(&exe, what, n));
    drained("native", |what, n| command(&exe, what, n));
    // The reports of an allocation have a trace.
    let o = common::run_exe(&exe, &["texts", "0"]);
    let err = String::from_utf8_lossy(&o.stderr).into_owned();
    if cfg!(target_arch = "x86_64") {
        assert!(err.contains("texts") && err.contains("oom.sq:"), "{err}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// Without the switch the limit is 4 GiB, and a request over it is refused in the same way (nothing is touched).
#[test]
fn a_native_program_refuses_what_is_over_four_gibibytes() {
    let dir = common::scratch("oom_plain");
    let exe = build(&dir, common::host_target(), "oom.exe", None, &[]);
    for n in [1i64 << 29, 1 << 30, 1 << 35, 1 << 39, (1 << 40) - 1] {
        expect("native, 4 GiB", "refused", n, Ok("1000 ok(0) 10000 item 9999"), command(&exe, "refused", n));
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The shell of a Linux: this one, or from Windows the WSL distribution of `SIQ_QEMU_WSL`.
struct Linux {
    distro: Option<String>,
}

impl Linux {
    fn here() -> Option<Linux> {
        if cfg!(target_os = "linux") {
            return Some(Linux { distro: None });
        }
        if cfg!(windows) {
            return common::qemu_wsl().map(|d| Linux { distro: Some(d) });
        }
        None
    }

    fn sh(&self, script: &str) -> Command {
        let mut c = match &self.distro {
            None => Command::new("sh"),
            Some(d) => {
                let mut c = Command::new("wsl");
                c.args(["-d", d, "--", "sh"]);
                c
            }
        };
        c.args(["-c", script]);
        c
    }

    fn path(&self, p: &Path) -> String {
        let p = p.to_string_lossy().replace('\\', "/");
        match p.split_once(":/") {
            Some((drive, rest)) => format!("/mnt/{}/{rest}", drive.to_lowercase()),
            None => p,
        }
    }
}

/// The system refuses, not the count of the runtime: `ulimit -v` of the child process alone.
#[test]
fn the_system_refuses_the_memory() {
    let Some(linux) = Linux::here() else { return };
    let dir = common::scratch("oom_ulimit");
    let exe = build(&dir, if cfg!(target_arch = "aarch64") { "linux-arm64" } else { "linux" }, "oom.elf", None, &[]);
    let path = linux.path(&exe);
    all("ulimit -v 32 MiB", false, |what, n| linux.sh(&format!("ulimit -v 32768; exec '{path}' {what} {n}")));
    let _ = std::fs::remove_dir_all(&dir);
}

/// The system refuses on Windows: the job object of the child process alone says how much it may commit.
#[cfg(windows)]
mod job {
    use super::*;
    use std::io::Write;
    use std::os::windows::io::AsRawHandle;
    use std::process::Stdio;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateJobObjectW(attributes: *const u8, name: *const u16) -> *mut u8;
        fn SetInformationJobObject(job: *mut u8, class: i32, info: *const u8, len: u32) -> i32;
        fn AssignProcessToJobObject(job: *mut u8, process: *mut u8) -> i32;
        fn CloseHandle(handle: *mut u8) -> i32;
    }

    const BYTES: u64 = 32 << 20;

    #[test]
    fn the_system_refuses_the_memory_on_windows() {
        let dir = common::scratch("oom_job");
        let exe = build(&dir, common::host_target(), "oom.exe", None, &[]);
        for (what, n, want) in CASES {
            // Its threads start when the memory is gone, and here the system has none for their stacks either: `cannot start a thread` is right then.
            if what == "given" {
                continue;
            }
            // `cmd` waits for a line, so the job is there before the program starts; a child is in the job of its parent.
            let mut c = Command::new("cmd");
            c.args(["/d", "/c", "set /p go= & .\\oom.exe", what, &n.to_string()]).current_dir(&dir).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
            let mut child = c.spawn().unwrap();
            // JOBOBJECT_EXTENDED_LIMIT_INFORMATION (144 bytes): LimitFlags at 16 (JOB_OBJECT_LIMIT_PROCESS_MEMORY), ProcessMemoryLimit at 112.
            let mut info = [0u64; 18];
            info[2] = 0x100;
            info[14] = BYTES;
            let job = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
            assert!(!job.is_null());
            unsafe {
                assert_ne!(SetInformationJobObject(job, 9, info.as_ptr() as *const u8, 144), 0);
                assert_ne!(AssignProcessToJobObject(job, child.as_raw_handle() as *mut u8), 0);
            }
            child.stdin.take().unwrap().write_all(b"\r\n").unwrap();
            let o = common::out_of(child.wait_with_output().unwrap());
            unsafe { CloseHandle(job) };
            check("job object", what, n, want, o);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// The translated runtime of AArch64 (`qemu-aarch64-static` where the processor is another one).
#[test]
fn an_aarch64_program_at_its_heap_limit() {
    let Some(linux) = Linux::here() else { return };
    let run = if cfg!(target_arch = "aarch64") {
        ""
    } else if linux.sh("command -v qemu-aarch64-static").output().is_ok_and(|o| o.status.success()) {
        "qemu-aarch64-static "
    } else {
        eprintln!("skipped: no qemu-aarch64-static");
        return;
    };
    let dir = common::scratch("oom_arm64");
    let exe = build(&dir, "linux-arm64", "oom.elf", Some(LIMIT), &[]);
    let path = linux.path(&exe);
    all("AArch64", true, |what, n| linux.sh(&format!("SIQ_THREADS=8 exec {run}'{path}' {what} {n}")));
    let _ = std::fs::remove_dir_all(&dir);
}

fn wasm_runtime() -> Option<Vec<String>> {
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

/// The memory of the module has a maximum of 32 MiB, so `memory.grow` itself refuses.
#[test]
fn a_wasm_module_at_the_end_of_its_memory() {
    let Some(rt) = wasm_runtime() else {
        eprintln!("skipped: no WASI runtime (wasmtime or node)");
        return;
    };
    let dir = common::scratch("oom_wasm");
    let module = build(&dir, "wasm", "oom.wasm", Some(LIMIT), &[]);
    all("wasm", false, |what, n| {
        // Its freed blocks are not joined and `memory.grow` has no way back, so the request of another size has no place there.
        let (what, n) = if what == "cached" { (what, 10) } else { (what, n) };
        let mut c = Command::new(&rt[0]);
        c.args(&rt[1..]).arg(&module).args([what, &n.to_string()]);
        c
    });
    drained("wasm", |what, n| {
        let mut c = Command::new(&rt[0]);
        c.args(&rt[1..]).arg(&module).args([what, &n.to_string()]);
        c
    });
    let _ = std::fs::remove_dir_all(&dir);
}

/// The interpreter refuses what a compiled program refuses by size.
#[test]
fn the_interpreter_refuses_by_size() {
    let dir = common::program("oom.sq", SOURCE);
    for n in [1i64 << 29, 1 << 35, (1 << 40) - 1] {
        let o = common::siq_in(&dir, &["run", "oom.sq", "--", "refused", &n.to_string()]);
        assert_eq!((o.stdout.trim(), o.status), ("1000 ok(0) 10000 item 9999", 0), "{}", o.stderr);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// A task whose trap is contained, with memory and when the fallible functions have taken all they give (they leave room for small objects, such as the copy of the message); running
/// out of memory in the task is not contained (the memory belongs to the whole program).
#[test]
fn a_contained_trap_without_memory() {
    if !matches!(common::host_target(), "windows" | "linux") {
        return;
    }
    let main = SOURCE.replace(
        "    } else if what == \"par\" {",
        r#"    } else if what == "sup_trap" or what == "sup_full" or what == "sup_texts" {
        let xs = [1, 2, 3]
        let kept = if what == "sup_full" { exhaust() } else { [] }
        let r = task.supervise(|s| s.spawn(|| if what == "sup_texts" { texts() } else { xs[n] }).try_join())
        match r {
            ok(x) => io.print("{x}")
            err(t) => io.print("contained: {t.message}")
        }
        keep_until(kept)
    } else if what == "sup_many" {
        // A few traps one after the other while there is no memory (each leaves what its task held, so not any number).
        let xs = [1, 2, 3]
        let kept = exhaust()
        var good = 0
        for i in 0..n {
            let r = task.supervise(|s| s.spawn(|| xs[i + 3]).try_join())
            match r {
                ok(_) => {}
                err(t) => if t.message == "index {i + 3} out of bounds for length 3" {
                    good += 1
                }
            }
        }
        io.print("{good}")
        keep_until(kept)
    } else if what == "par" {"#,
    );
    let dir = common::program("sup.sq", &main);
    let o = common::siq_in_env(&dir, &["build", "sup.sq", "--contain-traps", "-o", "sup.exe"], "SIQ_HEAP_LIMIT", LIMIT.as_ref());
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    let exe = dir.join("sup.exe");
    expect("contain", "sup_trap", 7, Ok("contained: index 7 out of bounds for length 3"), command(&exe, "sup_trap", 7));
    expect("contain", "sup_texts", 0, Err(TOO_MUCH), command(&exe, "sup_texts", 0));
    // Whatever thread the task runs on: one that starts when the memory is gone has never had any.
    for threads in ["1", "2", "3", "8", "64"] {
        for _ in 0..20 {
            let mut c = command(&exe, "sup_full", 7);
            c.env("SIQ_THREADS", threads);
            expect(&format!("contain, {threads} threads"), "sup_full", 7, Ok("contained: index 7 out of bounds for length 3"), c);
        }
        let mut c = command(&exe, "sup_many", 5);
        c.env("SIQ_THREADS", threads);
        expect(&format!("contain, {threads} threads"), "sup_many", 5, Ok("5"), c);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The server view: a handler that asks for memory with the fallible functions answers the refusal, and the next request and the ones beside it go on, at the limit of the heap. (A handler
/// that runs out of memory in an ordinary allocation ends the program, isolated or not: `siq topic tasks`.)
#[test]
fn a_handler_answers_that_there_is_no_memory() {
    let src = r#"use std.http
use std.task
fn wants(n: Int) -> Res[Int, AllocErr] {
    var xs: List[Int] = List.try_with_capacity(n)?
    while xs.len() < 1000 {
        xs.try_push(own xs.len())?
    }
    ok(xs.len())
}
fn main() !net !async !stdio {
    let srv = http.listen("127.0.0.1", 0).unwrap()
    let base = "http://127.0.0.1:{srv.port()}"
    task.scope(|s| {
        let _h = s.spawn(|| {
            let _e = srv.serve(|req| {
                let n = req.path[1..req.path.len()].int_or(0)
                match wants(n) {
                    ok(k) => http.reply(200, "{k}")
                    err(_) => http.reply(503, "no memory")
                }
            })
        })
        var line = ""
        for n in [10, 10000000, 1 << 35, 20, 10000000, 30] {
            match http.get("{base}/{n}") {
                ok(r) => line += "{r.status} "
                err(e) => line += "{e} "
            }
        }
        print(line)
        let r = [1, 2, 3, 4, 5, 6, 7, 8].par_map(|i| {
            match http.get("{base}/{if i % 2 == 0 { 10000000 } else { i }}") {
                ok(r) => r.status
                err(_) => 0
            }
        })
        print("{r}")
        srv.shutdown(1000)
    })
}
"#;
    let dir = common::program("server.sq", src);
    let o = common::siq_in_env(&dir, &["build", "server.sq", "-o", "server.exe"], "SIQ_HEAP_LIMIT", LIMIT.as_ref());
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    expect("http", "server", 0, Ok("200 503 503 200 503 200 \n[200, 503, 200, 503, 200, 503, 200, 503]"), command(&dir.join("server.exe"), "server", 0));
    let _ = std::fs::remove_dir_all(&dir);
}
