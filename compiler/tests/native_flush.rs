//! A large output of a native program is never cut short, and standard input is not taken for the end too early: a standard stream may be a pipe that
//! someone made non-blocking (Linux, macOS: `O_NONBLOCK`; Windows: `PIPE_NOWAIT`), and a write that finds it full answers EAGAIN (a short count, or none, on
//! Windows) with nothing lost, a read that finds it empty answers EAGAIN (ERROR_NO_DATA). The runtime waits and tries again (the way it does for a
//! short write), so a reader slower than the program gets all of it and the program ends with status 0; a stdin that is slower than the program is read to the
//! end. A reader that has gone, or a device that is full, still ends the writing (no loop) and the program.
//!
//! The host's own target runs everywhere; `linux-arm64` and `linux-riscv64` run through `qemu-user` on a Linux host (skipped without it).

mod common;

use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

const LINE_TAIL: &str = " abcdefghijklmnopqrstuvwxyz0123456789abcdefghijklmnopqrstuvwxyz0123456789abcdefghijklmnop";
const OUT: &str = "fn main(){\nfor i in 0..60000{\nprint(\"line {i} abcdefghijklmnopqrstuvwxyz0123456789abcdefghijklmnopqrstuvwxyz0123456789abcdefghijklmnop\")\n}\n}\n";
const ERR: &str = "use std.io\nfn main()!stdio{\nfor i in 0..60000{\nio.eprint(\"line {i} abcdefghijklmnopqrstuvwxyz0123456789abcdefghijklmnopqrstuvwxyz0123456789abcdefghijklmnop\")\n}\n}\n";
const IN: &str = "use std.io\nfn main()!stdio{\nlet text=io.read_all()\nio.print(\"{text.byte_len()}\")\n}\n";

fn want() -> String {
    (0..60000).map(|i| format!("line {i}{LINE_TAIL}\n")).collect()
}

#[cfg(unix)]
mod hard {
    use std::fs::File;
    use std::os::fd::{FromRawFd, OwnedFd};

    unsafe extern "C" {
        safe fn pipe(fds: *mut i32) -> i32;
        // Variadic: on Apple Silicon the argument goes on the stack, which a fixed declaration would not do.
        fn fcntl(fd: i32, cmd: i32, ...) -> i32;
    }

    #[cfg(target_os = "macos")]
    const O_NONBLOCK: i32 = 0x4;
    #[cfg(not(target_os = "macos"))]
    const O_NONBLOCK: i32 = 0o4000;

    /// A pipe (read end, write end); the end that the program gets is non-blocking.
    pub fn pipe_pair(hard_read: bool, hard_write: bool) -> (File, File) {
        let mut fds = [0i32; 2];
        assert_eq!(pipe(fds.as_mut_ptr()), 0);
        for (fd, hard) in [(fds[0], hard_read), (fds[1], hard_write)] {
            // F_SETFD FD_CLOEXEC: the program must not inherit the other end of its own pipe (it would never see the end of it).
            assert_eq!(unsafe { fcntl(fd, 2, 1) }, 0);
            if hard {
                let flags = unsafe { fcntl(fd, 3) };
                assert_eq!(unsafe { fcntl(fd, 4, flags | O_NONBLOCK) }, 0);
            }
        }
        unsafe { (File::from(OwnedFd::from_raw_fd(fds[0])), File::from(OwnedFd::from_raw_fd(fds[1]))) }
    }
}

#[cfg(windows)]
mod hard {
    use std::ffi::c_void;
    use std::fs::File;
    use std::os::windows::io::{FromRawHandle, OwnedHandle, RawHandle};

    #[link(name = "kernel32")]
    unsafe extern "system" {
        safe fn CreatePipe(read: *mut *mut c_void, write: *mut *mut c_void, attributes: *const c_void, size: u32) -> i32;
        safe fn SetNamedPipeHandleState(pipe: *mut c_void, mode: *const u32, max: *const u32, timeout: *const u32) -> i32;
    }

    /// A pipe (read end, write end), a small one; the end that the program gets is in no-wait mode (`PIPE_NOWAIT`).
    pub fn pipe_pair(hard_read: bool, hard_write: bool) -> (File, File) {
        let (mut r, mut w) = (std::ptr::null_mut(), std::ptr::null_mut());
        assert_ne!(CreatePipe(&mut r, &mut w, std::ptr::null(), 4096), 0);
        let nowait = 1u32;
        for (h, hard) in [(r, hard_read), (w, hard_write)] {
            if hard {
                assert_ne!(SetNamedPipeHandleState(h, &nowait, std::ptr::null(), std::ptr::null()), 0);
            }
        }
        unsafe { (File::from(OwnedHandle::from_raw_handle(r as RawHandle)), File::from(OwnedHandle::from_raw_handle(w as RawHandle))) }
    }
}

/// One program to run: the command that starts it (an emulator, then the executable) and where its files are.
struct Prog {
    cmd: Vec<String>,
    dir: PathBuf,
}

impl Prog {
    fn command(&self) -> Command {
        let mut c = Command::new(&self.cmd[0]);
        c.args(&self.cmd[1..]);
        c
    }
}

impl Drop for Prog {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// The program `src` built for the host, or for `target` (run by `runner`, the emulator).
fn build(name: &str, src: &str, target: Option<(&str, &[String])>) -> Option<Prog> {
    match target {
        None => {
            let exe = common::build_exe(name, src, &[]).unwrap();
            Some(Prog { cmd: vec![exe.to_string_lossy().into_owned()], dir: exe.parent().unwrap().to_path_buf() })
        }
        Some((target, runner)) => {
            let image = common::build_target_with(name, src, target, &[])?.unwrap();
            let dir = common::scratch_kept(name);
            let exe = dir.join(name);
            write_exe(&exe, &image);
            let mut cmd = runner.to_vec();
            cmd.push(exe.to_string_lossy().into_owned());
            Some(Prog { cmd, dir })
        }
    }
}

fn write_exe(path: &Path, image: &[u8]) {
    std::fs::write(path, image).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
}

/// The emulator that runs the executables of `target` here (`Some(vec![])`: this host does), if there is one.
fn runner(target: &str) -> Option<Vec<String>> {
    let arch = if target == "linux-arm64" { "aarch64" } else { "riscv64" };
    if cfg!(target_os = "linux") && std::env::consts::ARCH == arch {
        return Some(vec![]);
    }
    if !cfg!(target_os = "linux") {
        return None;
    }
    [format!("qemu-{arch}-static"), format!("qemu-{arch}")]
        .into_iter()
        .find(|q| Command::new(q).arg("--version").output().is_ok_and(|o| o.status.success()))
        .map(|q| vec![q])
}

/// Wait for `child` to end, at most `secs`: a program that loops on a failure is killed, and the test fails.
fn finish(mut child: Child, secs: u64) -> std::process::ExitStatus {
    let until = Instant::now() + Duration::from_secs(secs);
    loop {
        if let Some(s) = child.try_wait().unwrap() {
            return s;
        }
        if Instant::now() > until {
            let _ = child.kill();
            let _ = child.wait();
            panic!("the program did not end: it loops on a failed write");
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn drain_slowly(mut from: File) -> Vec<u8> {
    let mut got = Vec::new();
    let mut buf = vec![0u8; 65536];
    loop {
        let n = from.read(&mut buf).unwrap();
        if n == 0 {
            return got;
        }
        got.extend_from_slice(&buf[..n]);
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// The program writes 60000 lines on stdout (or stderr) that is a hard pipe; the reader is slow: all of it arrives, status 0, nothing on the other stream.
fn slow_reader(p: &Prog, stderr: bool) {
    let (rd, wr) = hard::pipe_pair(false, true);
    let mut c = p.command();
    c.stdin(Stdio::null());
    if stderr {
        c.stderr(Stdio::from(wr)).stdout(Stdio::piped());
    } else {
        c.stdout(Stdio::from(wr)).stderr(Stdio::piped());
    }
    let mut child = c.spawn().unwrap();
    drop(c);
    let other = if stderr { child.stdout.take().map(|mut s| std::thread::spawn(move || { let mut v = vec![]; let _ = s.read_to_end(&mut v); v })) } else { child.stderr.take().map(|mut s| std::thread::spawn(move || { let mut v = vec![]; let _ = s.read_to_end(&mut v); v })) };
    let got = drain_slowly(rd);
    let status = finish(child, 120);
    let other = other.unwrap().join().unwrap();
    assert_eq!((status.code(), common::text(&other)), (Some(0), String::new()));
    let want = want();
    assert_eq!(got.len(), want.len(), "the output was cut short");
    assert!(common::text(&got) == want, "the output differs");
}

/// The program reads standard input, a hard pipe whose writer is slow (the first bytes come after the program has found it empty): all of it is read.
fn slow_writer(p: &Prog) {
    let (rd, mut wr) = hard::pipe_pair(true, false);
    let mut c = p.command();
    c.stdin(Stdio::from(rd)).stdout(Stdio::piped()).stderr(Stdio::piped());
    let child = c.spawn().unwrap();
    drop(c);
    std::thread::sleep(Duration::from_millis(400));
    for k in 0..5 {
        let _ = wr.write_all(&[b'a' + k as u8; 100]);
        std::thread::sleep(Duration::from_millis(150));
    }
    drop(wr);
    let o = {
        let mut child = child;
        let mut out = child.stdout.take().unwrap();
        let mut err = child.stderr.take().unwrap();
        let t = std::thread::spawn(move || {
            let mut v = vec![];
            let _ = err.read_to_end(&mut v);
            v
        });
        let mut v = vec![];
        out.read_to_end(&mut v).unwrap();
        let status = finish(child, 60);
        (status, v, t.join().unwrap())
    };
    assert_eq!((o.0.code(), common::text(&o.1).trim().to_string(), common::text(&o.2)), (Some(0), "500".to_string(), String::new()));
}

/// The reader of standard output has gone (the writes fail with EPIPE or ERROR_NO_DATA, whether the pipe waits or not): the program ends, a signal or not.
fn reader_gone(p: &Prog, hard_write: bool) {
    let (rd, wr) = hard::pipe_pair(false, hard_write);
    drop(rd);
    let mut c = p.command();
    c.stdin(Stdio::null()).stdout(Stdio::from(wr)).stderr(Stdio::null());
    let child = c.spawn().unwrap();
    drop(c);
    finish(child, 60);
}

/// A device that refuses every write (`/dev/full`: ENOSPC): the program ends.
#[cfg(target_os = "linux")]
fn device_full(p: &Prog) {
    let mut c = p.command();
    c.stdin(Stdio::null()).stdout(File::options().write(true).open("/dev/full").unwrap()).stderr(Stdio::null());
    let child = c.spawn().unwrap();
    drop(c);
    finish(child, 60);
}

/// One scenario for one target: `which` is `out`, `err`, `input`, `gone` (the reader of standard output has gone) or `full` (a full device).
fn scenario(target: Option<(&str, &[String])>, which: &str) {
    let tag = target.map_or("host", |t| t.0).replace('-', "_");
    let src = match which {
        "err" => ERR,
        "input" => IN,
        _ => OUT,
    };
    let Some(p) = build(&format!("fl_{which}_{tag}"), src, target) else {
        eprintln!("skipped: the program does not build for {tag}");
        return;
    };
    match which {
        "out" => slow_reader(&p, false),
        "err" => slow_reader(&p, true),
        "input" => slow_writer(&p),
        "gone" => {
            reader_gone(&p, false);
            reader_gone(&p, true);
        }
        #[cfg(target_os = "linux")]
        "full" => device_full(&p),
        _ => eprintln!("skipped: {which} is not for this system"),
    }
}

/// The host's own target, and `linux-arm64` and `linux-riscv64` under qemu-user on a Linux host that is not one of them.
fn run(which: &str) {
    scenario(None, which);
}

fn run_emulated(target: &str, which: &str) {
    match runner(target) {
        Some(r) if !r.is_empty() => scenario(Some((target, &r)), which),
        Some(_) => eprintln!("skipped: this host runs {target}: the host test covers it"),
        None => eprintln!("skipped: no emulator for {target}"),
    }
}

macro_rules! scenarios {
    ($($which:ident: $doc:literal),*) => {
        mod host {
            $(#[doc = $doc] #[test] fn $which() { super::run(stringify!($which)); })*
        }
        mod linux_arm64 {
            $(#[doc = $doc] #[test] fn $which() { super::run_emulated("linux-arm64", stringify!($which)); })*
        }
        mod linux_riscv64 {
            $(#[doc = $doc] #[test] fn $which() { super::run_emulated("linux-riscv64", stringify!($which)); })*
        }
    };
}

scenarios! {
    out: "A large output to a hard pipe reaches a slow reader whole.",
    err: "The same on standard error.",
    input: "Standard input, a hard pipe with a slow writer, is read to the end.",
    gone: "The reader of standard output has gone: the program ends.",
    full: "A device that refuses writes: the program ends."
}
