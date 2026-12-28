//! The compiler under test, driven through its command line, for the tests that compile and run programs.
//!
//! `SIQ=path` names it. Without it, it is the Siqod compiler (`selfhost/`, the compiler of record) as it builds
//! itself: a seed (`SIQ_SEED=path`, else `bin/siq` as `bootstrap/bootstrap.sh` or `bootstrap.ps1` installs it)
//! compiles the sources into stage 1, and stage 1 compiles them into stage 2, which is tested. It is kept in
//! `selfhost/target` under a name that changes with the sources and the seed.
#![allow(dead_code)]

pub mod ceiling_cases;
pub mod gate_cases;
pub mod json;
pub mod lockpkg;
pub mod record;
pub mod sha256;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// The `--target` of the system the tests run on, for a test that names it and then runs what was built.
pub fn host_target() -> &'static str {
    if cfg!(windows) {
        "windows"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else if cfg!(target_arch = "aarch64") {
        "linux-arm64"
    } else {
        "linux"
    }
}

/// Whether `siq build --lib` makes no library for this host (AArch64 Linux so far), which it is asked; it says so, for a test that has to load one.
pub fn no_library_here() -> bool {
    if !cfg!(all(target_os = "linux", target_arch = "aarch64")) {
        return false;
    }
    let dir = program("probe.sq", "@export(c)\nfn one() -> I32 {\n    1\n}\n");
    let o = siq_in(&dir, &["build", "probe.sq", "--lib", "-o", "probe.so"]);
    let none = o.status != 0 && o.stderr.contains("`--lib` writes a shared library for");
    if none {
        eprintln!("skipped: `siq build --lib` has no shared library for linux-arm64 yet, so none is loaded");
    }
    none
}

/// The repository root.
pub fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

/// The compiler under test. The first call also raises the limit of open files of this process (see `raise_open_files`).
pub fn siq() -> PathBuf {
    static EXE: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    EXE.get_or_init(|| {
        raise_open_files();
        match std::env::var_os("SIQ") {
            Some(p) if !p.is_empty() => std::fs::canonicalize(&p).unwrap_or_else(|e| panic!("SIQ={}: {e}", Path::new(&p).display())),
            _ => build_siqod(),
        }
    })
    .clone()
}

#[cfg(unix)]
mod limits {
    #[repr(C)]
    pub struct Rlimit {
        pub cur: u64,
        pub max: u64,
    }
    unsafe extern "C" {
        pub fn getrlimit(resource: i32, limit: *mut Rlimit) -> i32;
        pub fn setrlimit(resource: i32, limit: *const Rlimit) -> i32;
    }
    pub const RLIMIT_NOFILE: i32 = if cfg!(target_os = "macos") { 8 } else { 7 };
}

/// Raises the soft limit of open files of this process (and so of every program it starts) to 10,240 or the hard limit, whichever is
/// lower. A macOS shell starts with 256, which `net_idle.sq` (600 sockets) does not fit in; the limit is the machine's setting, not a
/// property of the program, so the harness asks for what the programs of the repository need (the hard limit on macOS is unlimited, and a
/// call asks for no more than `kern.maxfilesperproc`, 61,440 on the Mac of the sweep, so 10,240 is a safe ask; a refusal is ignored).
pub fn raise_open_files() {
    #[cfg(unix)]
    unsafe {
        let mut l = limits::Rlimit { cur: 0, max: 0 };
        if limits::getrlimit(limits::RLIMIT_NOFILE, &mut l) == 0 && l.cur < 10240 {
            l.cur = l.max.min(10240);
            let _ = limits::setrlimit(limits::RLIMIT_NOFILE, &l);
        }
    }
}

/// The largest listen backlog the system keeps (`net.core.somaxconn` on Linux, `kern.ipc.somaxconn` on macOS), where the harness can read
/// it: a program cannot change it, it is a setting of the machine, and a larger backlog is cut to it.
pub fn backlog_limit() -> Option<u64> {
    if cfg!(target_os = "linux") {
        std::fs::read_to_string("/proc/sys/net/core/somaxconn").ok()?.trim().parse().ok()
    } else if cfg!(target_os = "macos") {
        let o = Command::new("sysctl").args(["-n", "kern.ipc.somaxconn"]).output().ok()?;
        String::from_utf8_lossy(&o.stdout).trim().parse().ok()
    } else {
        None
    }
}

/// Whether a program of the repository asks of this machine what it does not hold, so that a run leaves it out (and says so):
/// `net_options.sq` keeps 300 connections nobody has accepted in a listener made with a backlog of 1,024, and a machine whose limit is
/// lower cuts the backlog and fails the later connects (macOS keeps 128 unless it is set higher; 9.266).
pub fn left_out_here(file: &Path) -> bool {
    if file.file_name().is_some_and(|n| n == "net_options.sq")
        && let Some(limit) = backlog_limit()
        && limit < 1024
    {
        eprintln!("skipped: {} asks for a listen backlog of 1,024 and this system cuts it to {limit}", file.display());
        return true;
    }
    // `i03_flood.sq` (9.347) opens 300 connections at once to a server that listens with the default backlog of 128: Linux drops the connections past it and the
    // clients' TCP asks again, macOS answers the ones past `kern.ipc.somaxconn` with a reset (the system cuts a larger backlog to that setting), so the 172 that do not
    // fit fail there. The flood of `i08_server_process.sq` (200 clients from threads) is left out for the same reason, below.
    if file.file_name().is_some_and(|n| n == "i03_flood.sq") && cfg!(target_os = "macos") && backlog_limit().is_some_and(|l| l < 300) {
        eprintln!("skipped: {} opens 300 connections at once and this system refuses the ones past its listen backlog limit", file.display());
        return true;
    }
    // `i08_server_process.sq` takes 200 clients that connect from threads at once, with the same default backlog: it fits by luck of timing below 128 and fails there.
    if file.file_name().is_some_and(|n| n == "i08_server_process.sq") && cfg!(target_os = "macos") && backlog_limit().is_some_and(|l| l < 200) {
        eprintln!("skipped: {} takes 200 clients at once and this system refuses the ones past its listen backlog limit", file.display());
        return true;
    }
    // `net_connect_any.sq` needs 127.0.0.2 to be a loopback address (9.269); macOS has to alias it.
    if file.file_name().is_some_and(|n| n == "net_connect_any.sq") && cfg!(target_os = "macos") {
        eprintln!("skipped: {} needs 127.0.0.2 as a loopback address, which macOS has only with an alias", file.display());
        return true;
    }
    false
}

/// FNV-1a over the bytes.
fn fnv(mut h: u64, bytes: &[u8]) -> u64 {
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x100_0000_01b3);
    }
    h
}

const EXT: &str = if cfg!(windows) { ".exe" } else { "" };

/// The seed that builds the compiler under test: `SIQ_SEED`, else the installed `bin/siq`.
fn seed() -> PathBuf {
    if let Some(p) = std::env::var_os("SIQ_SEED").filter(|p| !p.is_empty()) {
        return std::fs::canonicalize(&p).unwrap_or_else(|e| panic!("SIQ_SEED={}: {e}", Path::new(&p).display()));
    }
    let installed = root().join("bin").join(format!("siq{EXT}"));
    assert!(
        installed.exists(),
        "no compiler to test: run `bootstrap/bootstrap.sh` (`powershell -File bootstrap\\bootstrap.ps1` on Windows) to install bin/siq, or name a seed with SIQ_SEED=path or the compiler to test with SIQ=path"
    );
    installed
}

/// `compiler build selfhost -o out`, with the execute bit.
fn compile_selfhost(compiler: &Path, out: &Path) {
    let dir = root().join("selfhost");
    let o = Command::new(compiler).current_dir(&dir).arg("build").arg("-o").arg(out).output().unwrap();
    assert!(o.status.success(), "{} did not build the Siqod compiler:\n{}", compiler.display(), String::from_utf8_lossy(&o.stderr));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(out, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
}

/// Stage 2 of the Siqod compiler from `selfhost/`: built when its sources (or the seed) changed, else the one built
/// before. Written under a temporary name and renamed, so concurrent runs agree.
fn build_siqod() -> PathBuf {
    let dir = root().join("selfhost");
    let seed = seed();
    let mut files = vec![dir.join("siq.toml"), seed.clone()];
    let mut srcs: Vec<PathBuf> = std::fs::read_dir(dir.join("src")).unwrap().map(|e| e.unwrap().path()).collect();
    srcs.sort();
    files.extend(srcs);
    let mut h = 0xcbf2_9ce4_8422_2325;
    for f in &files {
        h = fnv(h, f.file_name().unwrap().to_string_lossy().as_bytes());
        h = fnv(h, &std::fs::read(f).unwrap());
    }
    let target = dir.join("target");
    let exe = target.join(format!("siq-test-{h:016x}{EXT}"));
    if exe.exists() {
        return exe;
    }
    std::fs::create_dir_all(&target).unwrap();
    let stage1 = target.join(format!("siq-test-{h:016x}-{}-stage1{EXT}", std::process::id()));
    let tmp = target.join(format!("siq-test-{h:016x}-{}{EXT}", std::process::id()));
    compile_selfhost(&seed, &stage1);
    // The seed built the tree (stage 1): written down for `seed_built_the_tree`, so that no test builds it again.
    let _ = std::fs::write(exe.with_extension("seed"), fnv(0xcbf2_9ce4_8422_2325, &std::fs::read(&seed).unwrap()).to_string());
    compile_selfhost(&stage1, &tmp);
    let _ = std::fs::remove_file(&stage1);
    publish(&tmp, &exe);
    exe
}

/// Gives the file `tmp` the name `to` unless that name is taken, and removes `tmp`: of several runs that built the same compiler at
/// once the first wins. A later one must not replace its file (a rename does, on every system when nothing holds the file open): the
/// compiler's identity has its time of modification (`selfhost/src/selfid.sq`), so a replaced file makes every record and cache that
/// a running test wrote with it stale.
pub fn publish(tmp: &Path, to: &Path) {
    // A hard link fails where the name is taken; a file system without them gets a rename.
    if std::fs::hard_link(tmp, to).is_err() && !to.exists() {
        let _ = std::fs::rename(tmp, to);
    }
    let _ = std::fs::remove_file(tmp);
}

/// Whether `seed` (the executable at that path) is the one that built the compiler under test from `selfhost/` in this tree:
/// stage 1 was then compiled by it without a refusal, and a test that wants to know whether the seed can build the tree has its
/// answer (the compiler is named by `SIQ`: no answer, `false`).
pub fn seed_built_the_tree(seed: &Path) -> bool {
    let exe = siq();
    let Ok(note) = std::fs::read_to_string(exe.with_extension("seed")) else { return false };
    std::fs::read(seed).is_ok_and(|b| note.trim() == fnv(0xcbf2_9ce4_8422_2325, &b).to_string())
}

/// What a command printed, with `\r\n` as `\n`.
pub struct Out {
    pub status: i32,
    pub stdout: String,
    pub stderr: String,
}

pub fn text(b: &[u8]) -> String {
    String::from_utf8_lossy(b).replace("\r\n", "\n")
}

pub fn out_of(o: Output) -> Out {
    Out { status: o.status.code().unwrap_or(-1), stdout: text(&o.stdout), stderr: without_slow_notes(&text(&o.stderr)) }
}

/// `siq test` names a test that is still running after 30 s. Whether one is depends on how loaded the machine is, so a test that
/// compares what a command wrote to stderr does not see these lines.
fn without_slow_notes(stderr: &str) -> String {
    stderr.split_inclusive('\n').filter(|l| !(l.starts_with("note: test ") && l.contains(" is still running after "))).collect()
}

/// The directory the tests make their scratch directories in: `SIQOD_TEST_TMP` when it is set (and not empty), else the system's
/// temporary directory. It is created when it is missing. On macOS the system's directory is reached through a link (`/var` is
/// `/private/var`) and a program that asks for its working directory gets the real name, so a scratch path is given by its real name.
pub fn tmp_base() -> PathBuf {
    let base = match std::env::var_os("SIQOD_TEST_TMP").filter(|p| !p.is_empty()) {
        Some(p) => {
            let p = PathBuf::from(p);
            let _ = std::fs::create_dir_all(&p);
            p
        }
        None => std::env::temp_dir(),
    };
    if cfg!(target_os = "macos") { std::fs::canonicalize(&base).unwrap_or(base) } else { base }
}

/// The scratch directories made on the thread that runs a test are removed when it ends (its thread-local data is dropped,
/// also when the test panics); the ones made on any other thread (the main thread, a helper thread) when the process exits.
struct Sweep(Vec<PathBuf>);

impl Drop for Sweep {
    fn drop(&mut self) {
        for d in self.0.drain(..) {
            let _ = std::fs::remove_dir_all(d);
        }
    }
}

thread_local! {
    static OWN: std::cell::RefCell<Sweep> = const { std::cell::RefCell::new(Sweep(Vec::new())) };
}

static LATE: std::sync::Mutex<Vec<PathBuf>> = std::sync::Mutex::new(Vec::new());

unsafe extern "C" {
    safe fn atexit(f: extern "C" fn()) -> i32;
}

extern "C" fn sweep_late() {
    if let Ok(mut v) = LATE.lock() {
        for d in v.drain(..) {
            let _ = std::fs::remove_dir_all(d);
        }
    }
}

fn track(dir: &Path, whole_run: bool) {
    let t = std::thread::current();
    if !whole_run && t.name().is_some_and(|n| n != "main") && OWN.try_with(|o| o.borrow_mut().0.push(dir.to_path_buf())).is_ok() {
        return;
    }
    static HOOK: std::sync::Once = std::sync::Once::new();
    HOOK.call_once(|| {
        atexit(sweep_late);
    });
    if let Ok(mut v) = LATE.lock() {
        v.push(dir.to_path_buf());
    }
}

/// 5.9g2d2, the oracle: Khronos' `spirv-val` (`SPIRV_VAL` names the program; it is `spirv-val` otherwise) over every `.spv` file in `dir`, each under Vulkan 1.1's rules (SPIR-V 1.3);
/// a refusal fails the test. Returns how many modules it accepted: 0 where the tool is not installed (Windows and macOS; Linux: `apt install spirv-tools`), so a test says nothing
/// about the modules there and the Linux run is the documented check.
pub fn spirv_val_dir(dir: &Path) -> usize {
    let tool = std::env::var("SPIRV_VAL").unwrap_or_else(|_| "spirv-val".to_string());
    if !Command::new(&tool).arg("--version").output().is_ok_and(|o| o.status.success()) {
        eprintln!("skipped: no spirv-val here (apt install spirv-tools, or SPIRV_VAL=path): the modules of {} are not checked by Khronos' validator", dir.display());
        return 0;
    }
    let mut n = 0;
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.extension().is_some_and(|x| x == "spv") {
            let o = Command::new(&tool).args(["--target-env", "vulkan1.1"]).arg(&p).output().unwrap();
            assert!(o.status.success(), "spirv-val refuses {}: {}{}", p.display(), String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
            n += 1;
        }
    }
    n
}

/// A new, empty directory in `tmp_base()`, removed when the test that asked for it ends (see `Sweep`).
pub fn scratch(tag: &str) -> PathBuf {
    let dir = scratch_kept(tag);
    track(&dir, false);
    dir
}

/// `scratch` for a directory that outlives the test that made it (one made once for the whole run and shared by its tests): it is
/// removed when the process exits (when it gets to run its exit handlers).
pub fn scratch_shared(tag: &str) -> PathBuf {
    let dir = scratch_kept(tag);
    track(&dir, true);
    dir
}

/// A directory like `scratch`'s that nothing removes.
pub fn scratch_kept(tag: &str) -> PathBuf {
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = tmp_base().join(format!("siqod-{tag}-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// The directory `siq` keeps what it keeps between runs in for the tests (`SIQ_CACHE_DIR`): the user's own is not written to.
pub fn cache_dir() -> PathBuf {
    static DIR: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    DIR.get_or_init(|| scratch_shared("cache")).clone()
}

/// `siq ARGS` in `dir`.
pub fn siq_in(dir: &Path, args: &[&str]) -> Out {
    out_of(output_within(Command::new(siq()).current_dir(dir).args(args).env("SIQ_CACHE_DIR", cache_dir())).unwrap())
}

/// `siq ARGS` in `dir`, with how it ended (see `run_watched`).
pub fn siq_watched(dir: &Path, args: &[&str]) -> std::io::Result<Ran> {
    run_watched(Command::new(siq()).current_dir(dir).args(args).env("SIQ_CACHE_DIR", cache_dir()), None)
}

/// `siq ARGS` in `dir` with the environment variable `key` set to `value`.
pub fn siq_in_env(dir: &Path, args: &[&str], key: &str, value: &std::ffi::OsStr) -> Out {
    out_of(output_within(Command::new(siq()).current_dir(dir).args(args).env("SIQ_CACHE_DIR", cache_dir()).env(key, value)).unwrap())
}

/// The seconds a program the tests start may run (`SIQ_TEST_LIMIT`, else an hour: the longest, the tests of the compiler on its own interpreter, take
/// over half an hour on a slow machine).
fn limit() -> u64 {
    std::env::var("SIQ_TEST_LIMIT").ok().and_then(|s| s.parse().ok()).unwrap_or(3600)
}

/// `cmd.output()`, but the program is killed, and the test fails, once it has run longer than the limit: a
/// program that hangs fails its test instead of stopping the suite.
pub fn output_within(cmd: &mut Command) -> std::io::Result<Output> {
    output_within_input(cmd, None)
}

/// `output_within` with `input` as the program's standard input (written from a thread of its own, then closed: the
/// program sees the end); without input, standard input is empty (`/dev/null`).
pub fn output_within_input(cmd: &mut Command, input: Option<&[u8]>) -> std::io::Result<Output> {
    let r = run_watched(cmd, input)?;
    if r.timed_out {
        panic!("{:?} was killed after running for {} s (SIQ_TEST_LIMIT)", cmd, limit());
    }
    Ok(r.output)
}

/// The WSL distribution that `SIQ_QEMU_WSL` names, for the tests that boot a machine inside it (Windows). Not set: `None`, and a `skipped:` line says why. Set: the
/// distribution has to answer, or the test fails: a machine that was asked for and could not be reached is not a pass. Asked once for a test binary.
pub fn qemu_wsl() -> Option<String> {
    let Some(distro) = std::env::var("SIQ_QEMU_WSL").ok().filter(|d| !d.is_empty()) else {
        eprintln!("skipped: SIQ_QEMU_WSL is not set, so no machine is booted");
        return None;
    };
    static ANSWER: std::sync::OnceLock<Result<(), String>> = std::sync::OnceLock::new();
    let answer = ANSWER.get_or_init(|| {
        let mut cmd = Command::new("wsl");
        cmd.args(["-d", &distro, "--", "true"]);
        match run_watched(&mut cmd, None) {
            Ok(r) if !r.timed_out && r.output.status.success() => Ok(()),
            Ok(r) => Err(r.describe()),
            Err(e) => Err(format!("`wsl` did not start: {e}")),
        }
    });
    if let Err(why) = answer {
        panic!("SIQ_QEMU_WSL={distro}: WSL did not answer, so no machine can be booted (unset SIQ_QEMU_WSL to leave these tests out)\n{why}");
    }
    Some(distro)
}

/// How a program ended that `run_watched` ran.
pub struct Ran {
    pub output: Output,
    /// It ran longer than the limit and was killed for it: `output` is what it had written until then.
    pub timed_out: bool,
    pub elapsed: std::time::Duration,
    pub pid: u32,
}

impl Ran {
    /// The end of the program for the message of a failed test: `timed out` when that is what happened, the exit status, the time, the
    /// process id and both streams, also where they are empty. (On Windows a program that another one ends has the status it was given,
    /// 1 from `taskkill /F`, and no message.)
    pub fn describe(&self) -> String {
        let head = if self.timed_out { format!("timed out after the limit of {} s (SIQ_TEST_LIMIT), ended with ", limit()) } else { String::new() };
        format!(
            "{head}{} after {:.3} s (process {})\n--- stdout ({} bytes)\n{}\n--- stderr ({} bytes)\n{}\n---",
            self.output.status,
            self.elapsed.as_secs_f64(),
            self.pid,
            self.output.stdout.len(),
            text(&self.output.stdout),
            self.output.stderr.len(),
            text(&self.output.stderr)
        )
    }
}

/// `output_within_input` for a test that says itself what went wrong: a program that was killed at the limit is an answer too.
pub fn run_watched(cmd: &mut Command, input: Option<&[u8]>) -> std::io::Result<Ran> {
    use std::io::Write;
    use std::process::Stdio;
    // On Unix the program leads a process group of its own, so that the limit also ends what it started (a
    // grandchild that holds the pipes open would keep `wait_with_output` waiting after the program was killed).
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    let start = std::time::Instant::now();
    let mut child = cmd.stdin(if input.is_some() { Stdio::piped() } else { Stdio::null() }).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
    if let Some(bytes) = input {
        // From a thread: a program that writes a lot before it reads would otherwise fill its pipes and wait.
        let mut stdin = child.stdin.take().unwrap();
        let bytes = bytes.to_vec();
        std::thread::spawn(move || {
            let _ = stdin.write_all(&bytes);
        });
    }
    let pid = child.id();
    let (done, wait) = std::sync::mpsc::channel::<()>();
    let secs = limit();
    let watch = std::thread::spawn(move || {
        if wait.recv_timeout(std::time::Duration::from_secs(secs)) == Err(std::sync::mpsc::RecvTimeoutError::Timeout) {
            let _ = if cfg!(windows) {
                Command::new("taskkill").args(["/F", "/T", "/PID", &pid.to_string()]).output()
            } else {
                Command::new("kill").args(["-9", &format!("-{pid}")]).output()
            };
            true
        } else {
            false
        }
    });
    let out = child.wait_with_output();
    let elapsed = start.elapsed();
    let _ = done.send(());
    let timed_out = watch.join().unwrap_or(false);
    Ok(Ran { output: out?, timed_out, elapsed, pid })
}

/// `src` written as `name` in a new directory, which is returned.
pub fn program(name: &str, src: &str) -> PathBuf {
    let dir = scratch(name.trim_end_matches(".sq"));
    std::fs::write(dir.join(name), src).unwrap();
    dir
}

/// The message of the trap a `run` ended with: the last `error: ` line, without its head.
pub fn trap_message(stderr: &str) -> String {
    stderr.lines().filter(|l| l.starts_with("error: ")).last().map_or(String::new(), |l| l["error: ".len()..].to_string())
}

/// `siq run NAME -- ARGS` on the interpreter: what `main` printed, or the message of its trap. A program that does
/// not compile fails the test with its diagnostics.
pub fn interp_named(name: &str, src: &str, args: &[&str], flags: &[&str]) -> Result<String, String> {
    let dir = program(name, src);
    let mut all = vec!["run", name];
    all.extend_from_slice(flags);
    if !args.is_empty() {
        all.push("--");
        all.extend_from_slice(args);
    }
    let o = siq_in(&dir, &all);
    let _ = std::fs::remove_dir_all(&dir);
    match o.status {
        0 => Ok(o.stdout),
        101 => Err(trap_message(&o.stderr)),
        _ => panic!("`siq run` ended with status {}:\n{}{}", o.status, o.stdout, o.stderr),
    }
}

/// `siq run t.sq FLAGS` on the interpreter: what `main` printed, and the message of its trap if it ended with one;
/// `None` for a program that does not compile.
pub fn interp_full(src: &str, flags: &[&str]) -> Option<(String, Option<String>)> {
    interp_status(src, flags).map(|(out, trap, _)| (out, trap))
}

/// As `interp_full`, with the exit status of a program that ends normally: 0, or what `fn main() -> Int` returned (9.531).
pub fn interp_status(src: &str, flags: &[&str]) -> Option<(String, Option<String>, i32)> {
    let dir = program("t.sq", src);
    let mut all = vec!["run", "t.sq"];
    all.extend_from_slice(flags);
    let o = siq_in(&dir, &all);
    let _ = std::fs::remove_dir_all(&dir);
    match o.status {
        0 => Some((o.stdout, None, 0)),
        101 => Some((o.stdout, Some(trap_message(&o.stderr)), 101)),
        // A compile error ends with 1 or 2 and says so on the error output; any other status is what `main` returned.
        1 | 2 if o.stderr.contains("error") => None,
        s => Some((o.stdout, None, s)),
    }
}

/// `interp_named` for a file `t.sq`.
pub fn interp(src: &str) -> Result<String, String> {
    interp_named("t.sq", src, &[], &[])
}

/// `siq build NAME.sq -o OUT --check-leaks` and the flags: the executable, or what the compiler printed.
pub fn build_exe(name: &str, src: &str, flags: &[&str]) -> Result<PathBuf, String> {
    let dir = program(&format!("{name}.sq"), src);
    let file = format!("{name}.sq");
    let exe = dir.join(if flags.contains(&"wasm") { format!("{name}.wasm") } else { format!("{name}.exe") });
    let exe_s = exe.to_string_lossy().to_string();
    let mut all = vec!["build", file.as_str(), "-o", exe_s.as_str()];
    all.extend_from_slice(flags);
    let o = siq_in(&dir, &all);
    if o.status == 0 { Ok(exe) } else { Err(format!("{}{}", o.stdout, o.stderr)) }
}

/// `siq build NAME --target TARGET [--check-leaks]`: the image, or the errors of the backend (`error[E0218]: ...`, one
/// line each); `None` for a program that does not check or has no `main`.
pub fn build_target(name: &str, src: &str, target: &str, check_leaks: bool) -> Option<Result<Vec<u8>, Vec<String>>> {
    build_target_with(name, src, target, if check_leaks { &["--check-leaks"] } else { &[] })
}

/// `build_target` with other flags (`--check-leaks`, `-g`, `--no-opt`).
pub fn build_target_with(name: &str, src: &str, target: &str, flags: &[&str]) -> Option<Result<Vec<u8>, Vec<String>>> {
    let dir = program(name, src);
    let mut args = vec!["build", name, "--target", target, "-o", "image.out"];
    args.extend_from_slice(flags);
    let o = siq_in(&dir, &args);
    let bytes = std::fs::read(dir.join("image.out"));
    let _ = std::fs::remove_dir_all(&dir);
    if o.status == 0 {
        return Some(Ok(bytes.unwrap()));
    }
    // A diagnostic of the checker has a place (`  --> file:line:col`); the backend's errors are one line each.
    let lines: Vec<&str> = o.stderr.lines().collect();
    let errors: Vec<String> = lines.iter().filter(|l| l.starts_with("error")).map(|l| l.to_string()).collect();
    let placed = lines.windows(2).any(|w| w[0].starts_with("error") && w[1].starts_with("  --> "));
    if placed || errors.is_empty() || errors.iter().any(|e| e.contains("has no `fn main`")) {
        return None;
    }
    Some(Err(errors.into_iter().map(|e| e.strip_prefix("error: ").map(str::to_string).unwrap_or(e)).collect()))
}

/// `siq run NAME` on the interpreter with `input` on standard input: the status and both streams.
pub fn interp_stdin(name: &str, src: &str, input: &[u8]) -> Out {
    let dir = program(name, src);
    let o = out_of(output_within_input(Command::new(siq()).current_dir(&dir).args(["run", name]), Some(input)).unwrap());
    let _ = std::fs::remove_dir_all(&dir);
    o
}

/// An executable run with `input` on standard input (see `run_exe`): the status and both streams.
pub fn run_exe_stdin(path: &Path, args: &[&str], input: &[u8]) -> Out {
    out_of(output_within_input(Command::new(path).args(args), Some(input)).unwrap())
}

/// Run an executable with arguments. Linux refuses to run a file another test's child still holds open for writing
/// (it inherited the descriptor while this one was written); that passes.
pub fn run_exe(path: &Path, args: &[&str]) -> Output {
    run_exe_env(path, args, &[])
}

/// `run_exe` with environment variables set.
pub fn run_exe_env(path: &Path, args: &[&str], env: &[(&str, &std::ffi::OsStr)]) -> Output {
    let mut tries = 0;
    loop {
        match output_within(Command::new(path).args(args).envs(env.iter().copied())) {
            Err(e) if e.kind() == std::io::ErrorKind::ExecutableFileBusy && tries < 50 => {
                tries += 1;
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            r => break r.unwrap(),
        }
    }
}

/// `siq check --json` of `src` (as `t.sq`): the code of each finding, in order.
pub fn codes(src: &str) -> Vec<String> {
    findings(src).into_iter().map(|f| f.0).collect()
}

/// `siq check --json` of `src` (as `t.sq`): the code and message of each finding, in order.
pub fn findings(src: &str) -> Vec<(String, String)> {
    let dir = program("t.sq", src);
    let o = siq_in(&dir, &["check", "--json", "t.sq"]);
    let _ = std::fs::remove_dir_all(&dir);
    let v = json::parse(o.stdout.trim()).unwrap_or_else(|| panic!("`siq check --json` printed no JSON:\n{}{}", o.stdout, o.stderr));
    let mut out = vec![];
    for file in v.as_array().unwrap() {
        for d in file.get("diagnostics").and_then(|d| d.as_array()).unwrap_or(&[]) {
            let s = |k: &str| d.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
            out.push((s("code"), s("msg")));
        }
    }
    out
}

/// `siq check --json` of `src` (as `t.sq`): the diagnostics of the file.
pub fn check_json(src: &str) -> Vec<json::Value> {
    let dir = program("t.sq", src);
    let o = siq_in(&dir, &["check", "--json", "t.sq"]);
    let _ = std::fs::remove_dir_all(&dir);
    let v = json::parse(o.stdout.trim()).unwrap_or_else(|| panic!("`siq check --json` printed no JSON:\n{}{}", o.stdout, o.stderr));
    v.as_array().unwrap()[0].get("diagnostics").and_then(|d| d.as_array()).unwrap().to_vec()
}

/// The text the first fix of a JSON diagnostic puts in.
pub fn first_fix(d: &json::Value) -> String {
    d.get("fix").and_then(|f| f.as_array()).and_then(|f| f.first()).and_then(|f| f.get("with")).and_then(|w| w.as_str()).unwrap_or_else(|| panic!("no fix in {}", d.to_json())).to_string()
}

/// The codes `siq build` of `src` (as `t.sq`) reports, `error[E0444]` and `warning[W0001]` heads in order;
/// `comptime` evaluation runs only when building.
pub fn build_codes(src: &str) -> Vec<String> {
    let dir = program("t.sq", src);
    let o = siq_in(&dir, &["build", "t.sq", "-o", "t.out"]);
    let _ = std::fs::remove_dir_all(&dir);
    o.stderr
        .lines()
        .filter_map(|l| {
            let rest = l.strip_prefix("error[").or_else(|| l.strip_prefix("warning["))?;
            Some(rest.split(']').next()?.to_string())
        })
        .collect()
}

/// `siq check` of `src` (as `t.sq`): whether it passed, and the diagnostics as printed.
pub fn check(src: &str) -> (bool, String) {
    let dir = program("t.sq", src);
    let o = siq_in(&dir, &["check", "t.sq"]);
    let _ = std::fs::remove_dir_all(&dir);
    (o.status == 0, o.stderr)
}

/// One test or property of `siq test --json`.
pub struct TestResult {
    pub name: String,
    pub ok: bool,
    pub cases: Option<u64>,
    pub error: Option<String>,
}

/// `siq test --json` of `src` (as `t.sq`).
pub fn tests(src: &str) -> Vec<TestResult> {
    let dir = program("t.sq", src);
    let o = siq_in(&dir, &["test", "--json", "t.sq"]);
    let _ = std::fs::remove_dir_all(&dir);
    let v = json::parse(o.stdout.trim()).unwrap_or_else(|| panic!("`siq test --json` printed no JSON:\n{}{}", o.stdout, o.stderr));
    v.get("tests")
        .and_then(|t| t.as_array())
        .unwrap()
        .iter()
        .map(|t| TestResult {
            name: t.get("test").and_then(|x| x.as_str()).unwrap().to_string(),
            ok: matches!(t.get("ok"), Some(json::Value::Bool(true))),
            cases: t.get("cases").and_then(|x| x.as_i64()).map(|n| n as u64),
            error: t.get("error").and_then(|x| x.as_str()).map(str::to_string),
        })
        .collect()
}

/// Run `f` on every item, a few at a time (at most 8), results in the order of the items.
pub fn parallel<T: Sync, R: Send>(items: &[T], f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let n = std::thread::available_parallelism().map_or(2, |n| n.get()).clamp(1, 8);
    let next = std::sync::atomic::AtomicUsize::new(0);
    let results = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|s| {
        for _ in 0..n {
            // A big stack: the program generator recurses deeply.
            std::thread::Builder::new()
                .stack_size(64 << 20)
                .spawn_scoped(s, || {
                    loop {
                        let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        if i >= items.len() {
                            break;
                        }
                        let r = f(&items[i]);
                        results.lock().unwrap().push((i, r));
                    }
                })
                .unwrap();
        }
    });
    let mut v = results.into_inner().unwrap();
    v.sort_by_key(|(i, _)| *i);
    v.into_iter().map(|(_, r)| r).collect()
}

/// The status `run_limited` reports for a command it had to kill.
pub const TIMED_OUT: i32 = -999;

/// A command run to the end and killed after `secs` (a hang is a finding too: the status is `TIMED_OUT`). The limit is
/// generous, a guard against a hang and not a measure of speed.
pub fn run_limited(mut cmd: Command, secs: u64) -> Out {
    use std::io::Read;
    use std::process::Stdio;
    use std::time::{Duration, Instant};
    let mut child = cmd.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let mut stdout = child.stdout.take().unwrap();
    let mut stderr = child.stderr.take().unwrap();
    let t1 = std::thread::spawn(move || {
        let mut b = vec![];
        let _ = stdout.read_to_end(&mut b);
        b
    });
    let t2 = std::thread::spawn(move || {
        let mut b = vec![];
        let _ = stderr.read_to_end(&mut b);
        b
    });
    let start = Instant::now();
    let status = loop {
        if let Some(s) = child.try_wait().unwrap() {
            break s.code().unwrap_or(-1);
        }
        if start.elapsed() > Duration::from_secs(secs) {
            // The whole tree: a browser's helper processes would keep the pipes open after the parent was killed.
            if cfg!(windows) {
                let _ = Command::new("taskkill").args(["/F", "/T", "/PID", &child.id().to_string()]).output();
            }
            let _ = child.kill();
            let _ = child.wait();
            break TIMED_OUT;
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    Out { status, stdout: text(&t1.join().unwrap()), stderr: text(&t2.join().unwrap()) }
}

/// `src` with its `main` turned into `app_main` and a new `main` that runs it as a task of a host loop written in
/// Siqod (`task.run_hosted`: `sys_drive`, then a wait for the next time, socket or wake): the same program with the
/// scheduler as a guest of a loop instead of running its own. `None` when `main` is not a function of the file.
pub fn hosted(src: &str) -> Option<String> {
    let mut start = 0;
    for line in src.split_inclusive('\n') {
        let public = line.starts_with("pub fn main()");
        if public || line.starts_with("fn main()") {
            let open = start + line.find('{')?;
            let sig_from = start + line.find("()")? + 2;
            let effects = src[sig_from..open].replace("!async", "");
            let effects = effects.trim();
            let mut out = String::new();
            out.push_str(&src[..start]);
            out.push_str("fn app_main()");
            out.push_str(&src[sig_from..]);
            out.push_str(&format!(
                "\n{}fn main() {}{{\n    task.run_hosted(|| app_main())\n}}\n",
                if public { "pub " } else { "" },
                if effects.is_empty() { String::new() } else { format!("{effects} ") }
            ));
            return Some(out);
        }
        start += line.len();
    }
    None
}

/// A private X server for the Linux tests (`Xvfb`, started with a free display number it reports itself, killed when dropped), or the display
/// `SIQ_WINDOW_DISPLAY` names (`:0` is WSLg's, a developer's own screen: the windows are then shown there). `None` where there is neither.
pub struct XServer {
    pub child: Option<std::process::Child>,
    pub display: String,
}

impl Drop for XServer {
    fn drop(&mut self) {
        if let Some(c) = self.child.as_mut() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

/// Whether something listens on display `n` (the socket file, or the same name in the abstract namespace where a server could not make the file:
/// WSL mounts `/tmp/.X11-unix` read-only).
#[cfg(target_os = "linux")]
fn x_listening(n: u32) -> bool {
    use std::os::linux::net::SocketAddrExt;
    use std::os::unix::net::{SocketAddr, UnixStream};
    let name = format!("/tmp/.X11-unix/X{n}");
    if UnixStream::connect(&name).is_ok() {
        return true;
    }
    SocketAddr::from_abstract_name(name.as_bytes()).and_then(|a| UnixStream::connect_addr(&a)).is_ok()
}

/// A display to run the window tests on: `SIQ_WINDOW_DISPLAY` when it is set, else a private `Xvfb` on a number of its own (it has no access
/// control, listens on no port, and dies with the guard), `None` without one (no `Xvfb` installed, or the system is not Linux).
pub fn x_server() -> Option<XServer> {
    if let Some(d) = std::env::var_os("SIQ_WINDOW_DISPLAY").filter(|d| !d.is_empty()) {
        return Some(XServer { child: None, display: d.to_string_lossy().into_owned() });
    }
    #[cfg(target_os = "linux")]
    {
        use std::sync::atomic::{AtomicU32, Ordering};
        static NEXT: AtomicU32 = AtomicU32::new(0);
        for _attempt in 0..8 {
            let n = 100 + (std::process::id().wrapping_mul(7).wrapping_add(NEXT.fetch_add(1, Ordering::Relaxed).wrapping_mul(13))) % 800;
            let Ok(child) = Command::new("Xvfb")
                .args([&format!(":{n}"), "-screen", "0", "1280x720x24", "-nolisten", "tcp"])
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn()
            else {
                return None;
            };
            let mut server = XServer { child: Some(child), display: format!(":{n}") };
            for _wait in 0..100 {
                if x_listening(n) {
                    return Some(server);
                }
                if server.child.as_mut().and_then(|c| c.try_wait().ok()).flatten().is_some() {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
        }
    }
    None
}

/// The lines that `tests/web/net.sq` shows on its page, which the test in a browser (`tests/web.rs`) and the one on the fake page (`tests/web_fake.rs`) both expect (one line per
/// element, `id=text`).
pub const NET_PAGE_LINES: &[&str] = &[
    "dom=3 3 true true false item 3 true true true true true",
    "echo=200 true yes POST|tok123|application/json|{\"a\":1}",
    "missing=404 false true 0",
    "timeout=0 false timeout timeout",
    "slow=0 aborted",
    "delegate=item 2 via SPAN like true in item true kids 2",
    "delegate=item 3 via EM like false in item true kids 2",
    "seen=loads 0 false",
    "seen=loads 1 true",
    "seen=loads 1 false",
    "seen=loads 2 true",
    "ws=open|echo:hello|bin 3 3",
    "wsclose=1000 true",
    "sse=|open::|message:one:|like:two:7",
    "fileread=a.txt 5 text/plain hello 5",
    "upload=200 true fields:title,photo,box,extra;file:a.txt full true fields 4 hello a.txt",
    "upabort=0 aborted",
];

/// What a run printed on standard error without the warnings of `code` (`W0015`, say): the diagnostic block of a warning is its header line and
/// the indented lines after it. For programs that do on purpose what the warning is about (9.296: a generator seeded in `main`, to show what
/// a seed gives).
#[allow(dead_code)]
pub fn without_warning(stderr: &str, code: &str) -> String {
    let header = format!("warning[{code}]");
    let mut out = String::new();
    let mut skipping = false;
    for line in stderr.lines() {
        if line.starts_with(&header) {
            skipping = true;
        } else if skipping && line.starts_with(' ') {
        } else {
            skipping = false;
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

/// The hash that pins the text of the specification (9.123), computed from the files: what `siq topicsrc` writes into
/// the compiler. SHA-256 over every layer as `name`, length, text; the first 16 hex digits.
pub fn spec_hash() -> String {
    let spec = root().join("spec");
    let read = |p: &Path| std::fs::read_to_string(p).unwrap_or_else(|e| panic!("{}: {e}", p.display())).replace("\r\n", "\n");
    let mut topics: Vec<(String, String)> = std::fs::read_dir(spec.join("topics"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "md"))
        .map(|p| (p.file_stem().unwrap().to_string_lossy().to_string(), read(&p)))
        .collect();
    topics.sort();
    let mut layers = vec![("core".to_string(), read(&spec.join("core.md"))), ("full".to_string(), read(&spec.join("siqod.llms.md")))];
    layers.extend(topics);
    let mut all = String::new();
    for (name, text) in &layers {
        all.push_str(&format!("{name}\n{}\n{text}\n", text.len()));
    }
    let digest: String = sha256::sha256(all.as_bytes()).iter().map(|b| format!("{b:02x}")).collect();
    format!("sha256:{}", &digest[..16])
}

/// The line at the head of `llms.txt`, `SKILL.md`, `siq topic` and `start-task`, from `siq version` and the files.
pub fn pin_line() -> String {
    let ver = siq_in(&root(), &["version"]);
    assert_eq!(ver.status, 0, "{}", ver.stderr);
    let mut lines = ver.stdout.lines();
    let v = lines.next().expect("siq version line 1").trim();
    let ed_line = lines.next().expect("siq version line 2").trim();
    // `editions: 2027, 2028 (siq new: 2027)`
    let rest = ed_line.strip_prefix("editions: ").expect(ed_line);
    let (eds, cur_part) = rest.split_once(" (siq new: ").expect(ed_line);
    let cur = cur_part.strip_suffix(')').expect(ed_line);
    format!("{v} | editions: {eds} (default: {cur}) | spec: {}", spec_hash())
}

/// The most memory the process `pid` has used, in KiB (0 when the system does not say): the peak working set on Windows, `VmHWM` on Linux, the resident size on macOS.
pub fn memory_kb(pid: u32) -> u64 {
    #[cfg(windows)]
    {
        use std::ffi::c_void;
        #[repr(C)]
        struct Pmc {
            cb: u32,
            page_faults: u32,
            peak_working_set: usize,
            working_set: usize,
            rest: [usize; 6],
        }
        unsafe extern "system" {
            fn OpenProcess(access: u32, inherit: i32, pid: u32) -> *mut c_void;
            fn K32GetProcessMemoryInfo(h: *mut c_void, p: *mut Pmc, cb: u32) -> i32;
            fn CloseHandle(h: *mut c_void) -> i32;
        }
        unsafe {
            let h = OpenProcess(0x1000 | 0x0010, 0, pid);
            if h.is_null() {
                return 0;
            }
            let mut m = Pmc { cb: std::mem::size_of::<Pmc>() as u32, page_faults: 0, peak_working_set: 0, working_set: 0, rest: [0; 6] };
            let ok = K32GetProcessMemoryInfo(h, &mut m, m.cb);
            CloseHandle(h);
            if ok != 0 { (m.peak_working_set / 1024) as u64 } else { 0 }
        }
    }
    #[cfg(target_os = "linux")]
    {
        let t = std::fs::read_to_string(format!("/proc/{pid}/status")).unwrap_or_default();
        t.lines().find(|l| l.starts_with("VmHWM:")).and_then(|l| l.split_whitespace().nth(1)).and_then(|n| n.parse().ok()).unwrap_or(0)
    }
    #[cfg(target_os = "macos")]
    {
        let o = std::process::Command::new("ps").args(["-o", "rss=", "-p", &pid.to_string()]).output();
        o.ok().and_then(|o| String::from_utf8_lossy(&o.stdout).trim().parse().ok()).unwrap_or(0)
    }
    #[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
    {
        let _ = pid;
        0
    }
}

/// The processor time (user and system, every thread) the process `child` has used so far; `None` where it cannot be read.
#[cfg(windows)]
fn cpu_time(child: &std::process::Child) -> Option<std::time::Duration> {
    use std::os::windows::io::AsRawHandle;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetProcessTimes(process: *mut std::ffi::c_void, created: *mut u64, exited: *mut u64, kernel: *mut u64, user: *mut u64) -> i32;
    }
    let (mut created, mut exited, mut kernel, mut user) = (0, 0, 0, 0);
    let ok = unsafe { GetProcessTimes(child.as_raw_handle().cast(), &mut created, &mut exited, &mut kernel, &mut user) };
    // In units of 100 ns.
    (ok != 0).then(|| std::time::Duration::from_nanos((kernel + user) * 100))
}

#[cfg(target_os = "linux")]
fn cpu_time(child: &std::process::Child) -> Option<std::time::Duration> {
    let stat = std::fs::read_to_string(format!("/proc/{}/stat", child.id())).ok()?;
    // After the name in parentheses: the state is the first field, `utime` and `stime` the 12th and 13th, in ticks of 10 ms.
    let fields: Vec<&str> = stat.rsplit_once(')')?.1.split_whitespace().collect();
    let ticks = fields.get(11)?.parse::<u64>().ok()? + fields.get(12)?.parse::<u64>().ok()?;
    Some(std::time::Duration::from_millis(ticks * 10))
}

#[cfg(not(any(windows, target_os = "linux")))]
fn cpu_time(child: &std::process::Child) -> Option<std::time::Duration> {
    let o = Command::new("ps").args(["-o", "time=", "-p", &child.id().to_string()]).output().ok()?;
    // `[[hh:]mm:]ss.cc`
    let mut secs = 0.0;
    for part in String::from_utf8_lossy(&o.stdout).trim().split(':') {
        secs = secs * 60.0 + part.parse::<f64>().ok()?;
    }
    Some(std::time::Duration::from_secs_f64(secs))
}

/// `run_limited` where the limit is on the processor time the command uses, which does not grow while other programs have the
/// processors: the status is `TIMED_OUT` when it used more than `cpu_secs`. The time on the clock is bounded too, far out, so
/// that a command that waits for ever ends the test.
pub fn run_cpu_limited(mut cmd: Command, cpu_secs: u64) -> Out {
    use std::io::Read;
    use std::process::Stdio;
    use std::time::{Duration, Instant};
    let mut child = cmd.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let mut stdout = child.stdout.take().unwrap();
    let mut stderr = child.stderr.take().unwrap();
    let t1 = std::thread::spawn(move || {
        let mut b = vec![];
        let _ = stdout.read_to_end(&mut b);
        b
    });
    let t2 = std::thread::spawn(move || {
        let mut b = vec![];
        let _ = stderr.read_to_end(&mut b);
        b
    });
    let budget = Duration::from_secs(cpu_secs);
    let guard = Duration::from_secs(cpu_secs * 60);
    let start = Instant::now();
    let mut used = Duration::ZERO;
    let status = loop {
        // Read before the child is reaped: on Linux its figures go with it.
        used = used.max(cpu_time(&child).unwrap_or_default());
        if let Some(s) = child.try_wait().unwrap() {
            if cfg!(windows) {
                // The handle keeps the figures of a process that ended: these are the whole of them.
                used = used.max(cpu_time(&child).unwrap_or_default());
            }
            break if used > budget { TIMED_OUT } else { s.code().unwrap_or(-1) };
        }
        if used > budget || start.elapsed() > guard {
            let _ = child.kill();
            let _ = child.wait();
            break TIMED_OUT;
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    let (out, err) = (t1.join().unwrap(), t2.join().unwrap());
    Out { status, stdout: text(&out), stderr: text(&err) }
}
