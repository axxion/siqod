//! Code reload without a restart (5.12w3, `siq topic ffi`): `examples/hotlib` is a host that loads its logic as a library built with `siq build --lib`
//! (`asset_fs.Plugin`: a copy under a new name, loaded, the old one let go) while it keeps the state of the game in memory of its own. The logic is rebuilt 20 times while
//! the host runs; each build changes what the logic does and the host says so, with the state it kept; the process does not grow in handles, mapped images or files.
#![cfg(any(windows, target_os = "linux", target_os = "macos"))]

mod common;

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError};
use std::time::Duration;

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let p = e.unwrap().path();
        let target = to.join(p.file_name().unwrap());
        if p.is_dir() {
            copy(&p, &target);
        } else {
            std::fs::copy(&p, &target).unwrap();
        }
    }
}

fn library_file() -> &'static str {
    if cfg!(windows) {
        "logic.dll"
    } else if cfg!(target_os = "macos") {
        "liblogic.dylib"
    } else {
        "liblogic.so"
    }
}

fn demo(tag: &str) -> PathBuf {
    let dir = common::scratch(tag);
    copy(&common::root().join("examples/hotlib"), &dir);
    std::fs::create_dir_all(dir.join("target")).unwrap();
    dir
}

/// The logic library with `version() -> n`, built to `target/`.
fn build_logic(dir: &Path, n: usize) {
    let src = dir.join("src/logic.sq");
    let text = std::fs::read_to_string(&src).unwrap();
    // the example is in the canonical form of `siq fmt`: the number is the line after the head of the function
    let head = "pub fn version()->Int{\n";
    let at = text.find(head).expect("the version function");
    let from = at + head.len();
    let to = from + text[from..].find('\n').unwrap();
    let text = format!("{}{}{}", &text[..from], n, &text[to..]);
    std::fs::write(&src, text).unwrap();
    let out = format!("target/{}", library_file());
    // A build that fails once because the host was reading the file is not the library's fault: the build is the writer, the host a reader of copies.
    let o = common::siq_in(dir, &["build", "src/logic.sq", "--lib", "-o", &out]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
}

struct Host {
    child: Child,
    lines: Receiver<String>,
    seen: Vec<String>,
}

impl Host {
    fn start(dir: &Path, reloads: usize, hold: usize, notify: bool) -> Host {
        let mut args = vec!["--reloads".to_string(), reloads.to_string(), "--for".to_string(), "240000".to_string(), "--hold".to_string(), hold.to_string()];
        if notify {
            args.push("--notify".to_string());
        }
        Host::spawn(dir, "src/main.sq", "host", &args)
    }

    /// The host built from `source` (a program of the example) and started in `dir` with `args` and the library of `target/`.
    fn spawn(dir: &Path, source: &str, name: &str, args: &[String]) -> Host {
        let exe = dir.join(if cfg!(windows) { format!("{name}.exe") } else { name.to_string() });
        let o = common::siq_in(dir, &["build", source, "-o", &exe.to_string_lossy()]);
        assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
        let lib = format!("target/{}", library_file());
        let mut child = Command::new(&exe)
            .current_dir(dir)
            .args(["--lib", &lib])
            .args(args)
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .unwrap();
        let out = child.stdout.take().unwrap();
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            for line in BufReader::new(out).lines().map_while(Result::ok) {
                if tx.send(line).is_err() {
                    break;
                }
            }
        });
        Host { child, lines: rx, seen: vec![] }
    }

    /// The next line that starts with `prefix` (the others are kept in `seen`).
    fn wait_for(&mut self, prefix: &str) -> String {
        loop {
            match self.lines.recv_timeout(Duration::from_secs(120)) {
                Ok(l) => {
                    self.seen.push(l.clone());
                    if l.starts_with(prefix) {
                        return l;
                    }
                }
                Err(RecvTimeoutError::Timeout) => panic!("no `{prefix}` line from the host in 120 s; seen: {:?}", self.seen),
                Err(RecvTimeoutError::Disconnected) => panic!("the host ended before `{prefix}`; seen: {:?}", self.seen),
            }
        }
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// What the operating system says the process holds: handles (descriptors), images mapped from the copies, all images.
#[derive(Debug, PartialEq, Clone, Copy)]
struct Held {
    handles: usize,
    copies: usize,
    images: usize,
}

#[cfg(windows)]
fn held(child: &Child) -> Held {
    use std::os::windows::io::AsRawHandle;
    unsafe extern "system" {
        fn GetProcessHandleCount(process: *mut std::ffi::c_void, count: *mut u32) -> i32;
        fn K32EnumProcessModulesEx(process: *mut std::ffi::c_void, modules: *mut *mut std::ffi::c_void, cb: u32, needed: *mut u32, filter: u32) -> i32;
        fn K32GetModuleFileNameExW(process: *mut std::ffi::c_void, module: *mut std::ffi::c_void, name: *mut u16, size: u32) -> u32;
    }
    let process = child.as_raw_handle();
    let mut handles = 0u32;
    assert!(unsafe { GetProcessHandleCount(process, &mut handles) } != 0);
    let mut modules = vec![std::ptr::null_mut(); 4096];
    let mut needed = 0u32;
    assert!(unsafe { K32EnumProcessModulesEx(process, modules.as_mut_ptr(), (modules.len() * 8) as u32, &mut needed, 3) } != 0);
    let n = needed as usize / 8;
    let mut copies = 0;
    for m in &modules[..n] {
        let mut name = vec![0u16; 1024];
        let len = unsafe { K32GetModuleFileNameExW(process, *m, name.as_mut_ptr(), 1024) } as usize;
        if String::from_utf16_lossy(&name[..len]).contains(".siq-reload") {
            copies += 1;
        }
    }
    Held { handles: handles as usize, copies, images: n }
}

#[cfg(target_os = "linux")]
fn held(child: &Child) -> Held {
    let pid = child.id();
    let handles = std::fs::read_dir(format!("/proc/{pid}/fd")).unwrap().count();
    let maps = std::fs::read_to_string(format!("/proc/{pid}/maps")).unwrap();
    let copies = maps.lines().filter(|l| l.contains(".siq-reload") && !l.contains("(deleted)")).count();
    let images = maps.lines().filter(|l| l.contains(".so") && l.contains("r-xp")).count();
    Held { handles, copies, images }
}

#[cfg(target_os = "macos")]
fn held(child: &Child) -> Held {
    // `lsof` lists the open files of a process; the images are not files it holds open. The check is the descriptors.
    let o = Command::new("lsof").args(["-p", &child.id().to_string()]).output().unwrap();
    let text = String::from_utf8_lossy(&o.stdout).into_owned();
    Held { handles: text.lines().count(), copies: 0, images: 0 }
}

/// The logic of a game is rebuilt 20 times while the host runs: each build is a new behaviour (the version the library says, and the colour it makes from the state, which holds
/// the version), the state the host keeps in its own memory goes on across every reload, and the process holds no more handles, images or files after the twentieth than after the first.
#[test]
fn the_logic_library_is_rebuilt_twenty_times_while_the_host_runs() {
    if common::no_library_here() {
        return;
    }
    rebuilt_while_the_host_runs("hotlib-20", 20, false);
}

/// The same with the notices of the system in place of the look every 20 ms (`asset_fs.Plugin.with_notify`): `ReadDirectoryChangesW`, `inotify` or `kqueue` says the file was written.
#[test]
fn the_logic_library_reloads_on_a_notice_of_the_system_too() {
    if common::no_library_here() {
        return;
    }
    rebuilt_while_the_host_runs("hotlib-notify", 8, true);
}

fn rebuilt_while_the_host_runs(tag: &str, reloads: usize, notify: bool) {
    let dir = demo(tag);
    build_logic(&dir, 1);
    let mut host = Host::start(&dir, reloads, 1500, notify);
    assert_eq!(host.wait_for("loaded"), "loaded 1 logic 1");
    let mut baseline = None;
    let mut last_frame = 0i64;
    for n in 2..=reloads + 1 {
        build_logic(&dir, n);
        let line = host.wait_for("reloaded");
        let f: Vec<&str> = line.split_whitespace().collect();
        // reloaded GEN logic VERSION frame F score S colour C
        assert_eq!((f[0], f[2]), ("reloaded", "logic"), "{line}");
        let (generation, version, frame, score, colour): (usize, usize, i64, i64, i64) = (f[1].parse().unwrap(), f[3].parse().unwrap(), f[5].parse().unwrap(), f[7].parse().unwrap(), f[9].parse().unwrap());
        assert_eq!((generation, version), (n, n), "every build is a new version of the behaviour: {line}");
        assert!(frame > last_frame && score == frame, "the state the host keeps goes on: {line} (last frame {last_frame})");
        last_frame = frame;
        let k = ((frame * 5) % 360) * 255 / 360;
        assert_eq!(colour, k * 65536 + (n as i64 % 256) * 256 + (255 - k), "the new code made the colour: {line}");
        if n == 2 {
            baseline = Some(held(&host.child));
        }
    }
    host.wait_for("copies");
    host.wait_for("holding");
    let end = held(&host.child);
    let start = baseline.unwrap();
    assert!(end.handles <= start.handles + 1, "handles grew from {start:?} to {end:?}");
    assert_eq!(end.copies, start.copies, "images of copies: {start:?} to {end:?}");
    assert_eq!(end.images, start.images, "images: {start:?} to {end:?}");
    // The host ends by closing the library and removing its copy.
    let tail = host.wait_for("copies after close");
    assert_eq!(tail, "copies after close 0");
    assert!(host.seen.iter().any(|l| l == "copies 1"), "one copy while it runs: {:?}", host.seen);
    let count = host.seen.iter().filter(|l| l.starts_with("reloaded")).count();
    assert_eq!(count, reloads, "{:?}", host.seen);
    // A look can come while the build is still writing the file: the copy is short, it does not load (`failed: ...`), the old library stays, and the next look loads the whole one.
    for l in host.seen.iter().filter(|l| l.starts_with("failed")) {
        assert!(l.contains("cannot load") || l.contains("cannot read"), "{l}");
    }
    assert!(!host.seen.iter().any(|l| l.starts_with("not loaded")), "{:?}", host.seen);
    let left = std::fs::read_dir(dir.join("target/.siq-reload")).map(|d| d.count()).unwrap_or(0);
    let status = host.child.wait().unwrap();
    assert!(status.success());
    assert_eq!(left, 0, "no copy is left behind");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The host starts before the library is built: it says so, and loads it as soon as the build writes it. A file that is not a library (a build cut short) is `err` and the host
/// goes on with what it has, then loads the good one.
#[test]
fn the_library_may_come_later_and_a_broken_file_is_not_loaded() {
    if common::no_library_here() {
        return;
    }
    let dir = demo("hotlib-late");
    let mut host = Host::start(&dir, 2, 0, false);
    let first = host.wait_for("not loaded yet");
    assert!(first.contains("cannot read"), "{first}");
    assert_eq!(host.wait_for("loaded"), "loaded 0 logic 0");
    // not a library: garbage with the right name
    std::fs::write(dir.join("target").join(library_file()), b"this is not a shared library").unwrap();
    let failed = host.wait_for("failed");
    assert!(failed.starts_with("failed: "), "{failed}");
    build_logic(&dir, 7);
    let line = host.wait_for("reloaded");
    assert!(line.starts_with("reloaded 1 logic 7 frame "), "{line}");
    build_logic(&dir, 8);
    assert!(host.wait_for("reloaded").starts_with("reloaded 2 logic 8 frame "));
    host.wait_for("copies after close");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Windows will not write over a DLL that is loaded: the build of the library into the file the host has open fails, which is why the host loads a copy.
#[cfg(windows)]
#[test]
fn a_loaded_dll_cannot_be_written_over_so_the_host_loads_a_copy() {
    unsafe extern "system" {
        fn LoadLibraryA(name: *const u8) -> *mut std::ffi::c_void;
        fn FreeLibrary(module: *mut std::ffi::c_void) -> i32;
    }
    let dir = demo("hotlib-lock");
    build_logic(&dir, 1);
    let dll = dir.join("target").join(library_file());
    let c = format!("{}\0", dll.display());
    let h = unsafe { LoadLibraryA(c.as_ptr()) };
    assert!(!h.is_null());
    let o = common::siq_in(&dir, &["build", "src/logic.sq", "--lib", "-o", &format!("target/{}", library_file())]);
    assert_ne!(o.status, 0, "the build wrote over a loaded DLL?\n{}{}", o.stdout, o.stderr);
    assert!(o.stderr.contains("cannot write"), "{}", o.stderr);
    assert!(unsafe { FreeLibrary(h) } != 0);
    let o = common::siq_in(&dir, &["build", "src/logic.sq", "--lib", "-o", &format!("target/{}", library_file())]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The exit of 5.12w3: a window that stays open while the logic library is rebuilt and changes what the window draws. The window is hidden (Windows; the Mac when asked for with
/// `SIQ_WINDOW_TESTS=1`, since it belongs to the logged-in session); each build is a new version of the logic, the frame counter of the state goes on, and the pixel the window then
/// holds is the colour the new code made (`Color.rgb` keeps the red in the low byte).
#[test]
fn a_window_stays_open_while_the_logic_that_draws_it_is_rebuilt() {
    if !cfg!(windows) && !(cfg!(target_os = "macos") && std::env::var("SIQ_WINDOW_TESTS").is_ok_and(|v| v == "1")) {
        eprintln!("skipped: the example with a window is run on Windows, and on macOS with SIQ_WINDOW_TESTS=1");
        return;
    }
    let dir = demo("hotlib-window");
    build_logic(&dir, 1);
    let mut host = Host::spawn(&dir, "src/win_main.sq", "win", &["--hidden".to_string(), "--reloads".to_string(), "4".to_string()]);
    let first = host.wait_for("");
    if first.starts_with("no window") {
        return;
    }
    assert_eq!(first, "loaded 1 logic 1");
    let mut last_frame = 0i64;
    for n in 2..=5usize {
        build_logic(&dir, n);
        let line = host.wait_for("reloaded");
        let f: Vec<&str> = line.split_whitespace().collect();
        // reloaded GEN logic VERSION frame F colour C drawn D
        let (generation, version, frame, colour, drawn): (usize, usize, i64, i64, i64) = (f[1].parse().unwrap(), f[3].parse().unwrap(), f[5].parse().unwrap(), f[7].parse().unwrap(), f[9].parse().unwrap());
        assert_eq!((generation, version), (n, n), "{line}");
        assert!(frame > last_frame, "the state goes on: {line}");
        last_frame = frame;
        let k = ((frame * 5) % 360) * 255 / 360;
        assert_eq!(colour, k * 65536 + (n as i64 % 256) * 256 + (255 - k), "the new code made the colour: {line}");
        let (r, g, b) = (colour / 65536, colour / 256 % 256, colour % 256);
        assert_eq!(drawn, 0xFF00_0000 + b * 65536 + g * 256 + r, "the window held the colour the new code made: {line}");
    }
    assert!(host.child.wait().unwrap().success(), "the window closes by itself after the last reload: {:?}", host.seen);
    let _ = std::fs::remove_dir_all(&dir);
}
