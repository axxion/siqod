//! A.2: on Linux itself, the crash handler of the runtime (`sigaltstack` and `rt_sigaction` for SIGSEGV and SIGBUS) and the heap cap. The programs are built with
//! `--target linux` and run by the kernel: directly on an x86-64 Linux host, through the WSL distribution `Ubuntu` on Windows (only where it has `/root/.siq`, the mark
//! of the distribution this project tests in). Skipped elsewhere.

mod common;

use std::path::Path;
use std::process::Command;

const DEEP: &str = "fn depth(n: Int) -> Int {\n    if n == 0 { 0 } else { 1 + depth(n - 1) }\n}\npub fn main() {\n    let _x = depth(100000000)\n}\n";

const DEEP_THREAD: &str = "use std.io\nuse std.task\nfn depth(n: Int) -> Int {\n    if n == 0 { 0 } else { 1 + depth(n - 1) }\n}\npub fn main() !io !async {\n    let h = task.spawn_thread(|| depth(100000000))\n    io.print(\"{h.join()}\")\n}\n";

const WILD: &str = "use std.io\nfn peek(n: Int) -> Int !io !unsafe {\n    if n > 0 {\n        return peek(n - 1) + 1\n    }\n    unsafe {\n        let p: Ptr[Int] = Ptr.from_addr(16)\n        p.read()\n    }\n}\npub fn main() !io !unsafe {\n    io.print(\"{peek(3)}\")\n}\n";

/// A shared mapping of an empty file: the page is mapped, the file has nothing there, and the kernel sends SIGBUS (not SIGSEGV).
const BUS: &str = "use std.io\nextern \"c\" {\n    fn tmpfile() -> Int\n    fn fileno(f: Int) -> Int\n    fn mmap(addr: Int, len: Int, prot: Int, flags: Int, fd: Int, off: Int) -> Int\n}\nfn touch() -> Int !unsafe !ffi {\n    unsafe {\n        let at = mmap(0, 4096, 3, 1, fileno(tmpfile()), 0)\n        let p: Ptr[Int] = Ptr.from_addr(at.to[U64]())\n        p.read()\n    }\n}\npub fn main() !io !unsafe !ffi {\n    io.print(\"mapped\")\n    io.print(\"{touch()}\")\n}\n";

/// The runtime takes at most 4 GiB from the system (9.731); the pages of these lists are not touched.
const HEAP: &str = "use std.io\nfn main() !io {\n    var keep: List[List[Int]] = []\n    for i in 0..6 {\n        var xs: List[Int] = List.with_capacity(134217728)\n        xs.push(i)\n        keep.push(xs)\n        io.print(\"held {i + 1} GiB\")\n    }\n    io.print(\"kept {keep.len()}\")\n}\n";

/// How a Linux executable at `exe` is run here, or `None` where it cannot be.
fn command(exe: &Path) -> Option<Command> {
    if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(exe, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        return Some(Command::new(exe));
    }
    if !cfg!(windows) {
        return None;
    }
    let guard = Command::new("wsl").args(["-d", "Ubuntu", "--", "bash", "-c", "test -d /root/.siq"]).output();
    if !guard.is_ok_and(|o| o.status.success()) {
        return None;
    }
    let path = std::fs::canonicalize(exe).unwrap().to_string_lossy().trim_start_matches(r"\\?\").replace('\\', "/");
    let o = Command::new("wsl").args(["-d", "Ubuntu", "--", "wslpath", "-u", &path]).output().expect("wslpath");
    let unix = String::from_utf8_lossy(&o.stdout).trim().to_string();
    let mut c = Command::new("wsl");
    // `--exec`: no shell of the distribution between; a file on a mounted Windows drive is executable as it is.
    c.args(["-d", "Ubuntu", "--exec", &unix]);
    Some(c)
}

/// The status, standard output and standard error of `src` built for Linux and run there.
fn run(tag: &str, src: &str) -> Option<(i32, String, String)> {
    let image = common::build_target("t.sq", src, "linux", false).expect("the program does not check").unwrap_or_else(|e| panic!("{tag}: {e:?}"));
    let dir = common::scratch(tag);
    let exe = dir.join(tag);
    std::fs::write(&exe, image).unwrap();
    let Some(mut c) = command(&exe) else {
        eprintln!("skipped: no x86-64 Linux here (neither the host nor the WSL distribution Ubuntu with /root/.siq)");
        return None;
    };
    let o = common::output_within(&mut c).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    Some((o.status.code().unwrap_or(-1), common::text(&o.stdout), common::text(&o.stderr)))
}

fn traps(tag: &str, src: &str, before: &str, message: &str, frame: &str) {
    let Some((status, out, err)) = run(tag, src) else { return };
    assert_eq!((status, out.as_str()), (101, before), "{tag}: {err}");
    assert!(err.starts_with(message), "{tag}: {err}");
    assert!(err.contains(frame), "{tag}: no `{frame}` in the trace: {err}");
}

#[test]
fn a_stack_overflow_ends_with_a_message_and_a_trace() {
    traps("linux_overflow", DEEP, "", "error: stack overflow: recursion too deep\n", "  in depth");
}

#[test]
fn a_stack_overflow_on_a_thread_ends_the_same_way() {
    traps("linux_overflow_thread", DEEP_THREAD, "", "error: stack overflow: recursion too deep\n", "  in depth");
}

#[test]
fn a_wild_pointer_ends_with_a_message_and_a_trace() {
    traps("linux_segv", WILD, "", "error: invalid memory access\n", "  in peek");
}

#[test]
fn a_bus_error_ends_with_a_message_and_a_trace() {
    traps("linux_bus", BUS, "mapped\n", "error: invalid memory access\n", "  in ");
}

#[test]
fn the_heap_cap_ends_with_out_of_memory() {
    let Some((status, out, err)) = run("linux_heap", HEAP) else { return };
    assert_eq!((status, out.as_str()), (101, "held 1 GiB\nheld 2 GiB\nheld 3 GiB\n"), "{err}");
    assert!(err.starts_with("error: out of memory\n"), "{err}");
}
