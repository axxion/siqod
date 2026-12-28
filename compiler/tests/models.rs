//! `std.mmap`, `std.safetensors` and `std.gguf` (8.4): the package `tests/models` reads small model files (`data/`) made by an independent oracle
//! (`gen/make_models.py`, the Python 3 standard library only: it uses none of the Siqod code and no download) and prints the tensor lists, the values, the
//! dequantised numbers and the verdict on every hostile file; `expected.txt` is what the oracle printed. The same lines on the interpreter (where a map is a
//! read into memory) and natively (where it is the system's map, with 1, 2 and 8 threads). The laws and hand-made cases (`src/models_props.sq`) run on the
//! interpreter and as native programs, and the header parsers are fuzzed. The parsers over `Bytes` build for WebAssembly and for a kernel.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

const CHECK: &str = "compiler/tests/models";

fn package(tag: &str) -> PathBuf {
    let dir = common::scratch(tag);
    copy(&common::root().join(CHECK), &dir);
    dir
}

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

fn expected() -> String {
    std::fs::read_to_string(common::root().join(CHECK).join("expected.txt")).unwrap().replace("\r\n", "\n")
}

fn assert_lines(out: &str, what: &str) {
    let got = out.replace("\r\n", "\n");
    let want = expected();
    if got != want {
        let first = got.lines().zip(want.lines()).position(|(a, b)| a != b).unwrap_or(got.lines().count().min(want.lines().count()));
        panic!(
            "{what}: the lines differ from {CHECK}/expected.txt, first at line {}:\n got: {}\nwant: {}",
            first + 1,
            got.lines().nth(first).unwrap_or("(none)"),
            want.lines().nth(first).unwrap_or("(none)")
        );
    }
}

#[test]
fn the_cases_are_the_oracles_lines_on_the_interpreter() {
    let dir = package("models-interp");
    let o = common::siq_in(&dir, &["test", "src/models_cases.sq"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    assert!(o.stdout.contains(" passed, 0 failed"), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_laws_and_the_hand_made_cases_hold() {
    let dir = package("models-props");
    let o = common::siq_in(&dir, &["test", "src/models_props.sq", "src/maps_check.sq", "src/gguf_text.sq", "--jobs", "4"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    assert!(o.stdout.contains(" passed, 0 failed"), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_tests_pass_as_native_programs_too() {
    let dir = package("models-native-tests");
    let o = common::siq_in(&dir, &["test", "src/models_props.sq", "src/models_cases.sq", "src/maps_check.sq", "src/gguf_text.sq", "--native", "--jobs", "4"]);
    assert_eq!(o.status, 0, "{}\n{}", o.stdout, o.stderr);
    assert!(o.stdout.contains(" passed, 0 failed"), "{}", o.stdout);
    assert!(o.stderr.contains("ran natively"), "{}", o.stderr);
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_cases_are_the_oracles_lines_natively_for_every_number_of_threads() {
    let dir = package("models-native");
    let exe = dir.join(if cfg!(windows) { "run.exe" } else { "run" });
    let o = common::siq_in(&dir, &["build", "src/models_cases.sq", "-o", &exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    for threads in ["1", "2", "8"] {
        let ran = common::output_within(Command::new(&exe).current_dir(&dir).env("SIQ_THREADS", threads)).unwrap();
        assert_eq!((ran.status.code(), String::from_utf8_lossy(&ran.stderr).into_owned()), (Some(0), String::new()), "{threads} threads");
        assert_lines(&common::text(&ran.stdout), &format!("native, {threads} threads"));
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// `maps_check.sq` as a program: native it asks the system for the map (`is_os_map`), and every check prints its line.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_map_checks_run_as_a_native_program() {
    let dir = package("models-maps");
    let exe = dir.join(if cfg!(windows) { "maps.exe" } else { "maps" });
    let o = common::siq_in(&dir, &["build", "src/maps_check.sq", "-o", &exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let ran = common::output_within(Command::new(&exe).current_dir(&dir)).unwrap();
    assert_eq!((ran.status.code(), String::from_utf8_lossy(&ran.stderr).into_owned()), (Some(0), String::new()));
    assert_eq!(common::text(&ran.stdout).replace("\r\n", "\n").lines().count(), 11);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The map is the system's (the pages of the file), not a copy: a file of 64 MiB opens at once, reads at both ends, and a read of the last bytes is right.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn a_big_file_is_mapped_and_not_read() {
    let dir = common::scratch("models-bigmap");
    let big = dir.join("big.bin");
    let n: usize = 64 << 20;
    let mut data = vec![0u8; n];
    for (i, b) in data.iter_mut().enumerate() {
        *b = (i.wrapping_mul(2654435761) >> 7) as u8;
    }
    std::fs::write(&big, &data).unwrap();
    let src = r#"use std.mmap
fn main()!fs!env{
let m=mmap.map(arg(0)).unwrap()
print("{m.is_os_map()} {m.len()}")
let a=m.i64_le(0).unwrap()
let z=m.i64_le(m.len()-8).unwrap()
print("{a} {z}")
let r=m.region(1000000,16).unwrap()
print("{r.u8(0).unwrap()} {r.u8(15).unwrap()} {r.u32_le(4).unwrap()}")
print("{m.bytes(m.len()-4,m.len()).unwrap().hex()}")
m.close()
print("{m.u8(0).is_none()}")
}
"#;
    std::fs::write(dir.join("big.sq"), src).unwrap();
    let exe = dir.join(if cfg!(windows) { "big.exe" } else { "big" });
    let o = common::siq_in(&dir, &["build", "big.sq", "-o", &exe.to_string_lossy()]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let ran = common::output_within(Command::new(&exe).current_dir(&dir).arg(&big)).unwrap();
    assert_eq!(ran.status.code(), Some(0), "{}", String::from_utf8_lossy(&ran.stderr));
    let out = common::text(&ran.stdout);
    let le = |at: usize, k: usize| data[at..at + k].iter().rev().fold(0u64, |a, &b| a << 8 | b as u64);
    let want = format!(
        "true {n}\n{} {}\n{} {} {}\n{}\ntrue\n",
        le(0, 8) as i64,
        le(n - 8, 8) as i64,
        data[1000000],
        data[1000015],
        le(1000004, 4),
        data[n - 4..].iter().map(|b| format!("{b:02x}")).collect::<String>()
    );
    assert_eq!(out.replace("\r\n", "\n"), want);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A map and reads of the same file through `std.fs` (a whole `read`, `read_at`, `seek` and `read`, a `BufReader` in odd pieces) agree on 4,000 `F32`
/// (a tester saw them part after the first 552 on Windows, which `mmap.map` cannot cause: it opens a handle of its own and closes it after the section is made; `read_at` keeps
/// the position the library holds, whatever a positional `ReadFile` does to the handle's own). On the interpreter and natively.
#[test]
fn a_map_and_the_reads_of_the_same_file_agree() {
    let src = r#"use std.mmap
use std.fs
fn main()!fs{
var buf:Buf[F32]=Buf.new(4000)
for i in 0..4000{
buf[i]=(i.to[Float]()*0.37-5.0).to[F32]()
}
fs.write_bytes("same.bin",buf.to_bytes()).unwrap()
let m=mmap.map("same.bin").unwrap()
let f=fs.open("same.bin").unwrap()
let all=f.read(16000).unwrap()
var bad=0
for i in 0..4000{
if m.bytes(i*4,i*4+4).unwrap()!=all[i*4..i*4+4]{
bad+=1
}
if m.f32_le(i*4).unwrap()!=buf[i]{
bad+=1
}
if f.read_at(i*4,4).unwrap()!=m.bytes(i*4,i*4+4).unwrap(){
bad+=1
}
}
print("whole and positional: {all.len()} {m.len()} bad {bad}")
let _s=f.seek(fs.Seek.Start(0)).unwrap()
var seq=0
for i in 0..4000{
if f.read(4).unwrap()!=m.bytes(i*4,i*4+4).unwrap(){
seq+=1
}
}
print("sequential: bad {seq}")
let g=fs.open("same.bin").unwrap()
let a=g.read(100).unwrap()
let _z=g.read_at(8000,4).unwrap()
let b=g.read(4).unwrap()
print("position kept: {a==m.bytes(0,100).unwrap() and b==m.bytes(100,104).unwrap()}")
let r=fs.buf_reader_with(fs.open("same.bin").unwrap(),64)
var off=0
var k=0
var odd=0
while off<m.len(){
let got=r.read(1+(k*37)%61).unwrap()
k+=1
if got.is_empty(){
break
}
if got!=m.bytes(off,off+got.len()).unwrap(){
odd+=1
}
off+=got.len()
}
print("buffered: {off} bad {odd}")
f.close().unwrap()
m.close()
}
"#;
    let dir = common::scratch("models-same-file");
    std::fs::write(dir.join("same.sq"), src).unwrap();
    let run = common::siq_in(&dir, &["run", "same.sq"]);
    assert_eq!(run.status, 0, "{}{}", run.stdout, run.stderr);
    let exe = dir.join(if cfg!(windows) { "same.exe" } else { "same" });
    let b = common::siq_in(&dir, &["build", "same.sq", "-o", &exe.to_string_lossy()]);
    assert_eq!(b.status, 0, "{}", b.stderr);
    let ran = common::output_within(Command::new(&exe).current_dir(&dir)).unwrap();
    assert_eq!(ran.status.code(), Some(0), "{}", String::from_utf8_lossy(&ran.stderr));
    let native = common::text(&ran.stdout).replace("\r\n", "\n");
    let want = "whole and positional: 16000 16000 bad 0\nsequential: bad 0\nposition kept: true\nbuffered: 16000 bad 0\n";
    assert_eq!(run.stdout.replace("\r\n", "\n"), want, "interpreter");
    assert_eq!(native, want, "native");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A file that another process cuts short while it is mapped (Linux): the map's next read of a page past the new end is a fault, which ends the program the way every wild access does (`error: invalid memory access`,
/// status 101: not wrong data, not a hang), and `mmap.read_copy` of the same file survives it and reads the old bytes. The program (built for Linux, run on Linux, or in WSL `Ubuntu` where the host is Windows:
/// the guard, the slot lock of the machine) tells on standard error when it has read the first page and waits for a line on standard input; the script cuts the file to nothing, then sends the line. Skipped
/// where there is no Linux to run it.
#[cfg(any(windows, target_os = "linux"))]
#[test]
fn a_map_of_a_file_cut_by_another_process_aborts_cleanly_and_a_copy_does_not() {
    let dir = common::scratch("models-cut");
    let src = r#"use std.mmap
use std.io
fn main()!fs!env!io{
let m=if arg(1)=="map"{mmap.map(arg(0)).unwrap()}else{mmap.read_copy(arg(0)).unwrap()}
io.eprint("ready {m.u8(0).unwrap()} {m.is_os_map()}")
let _go=io.read_line()
print("after {m.u8(40000).unwrap_or(-1)} {m.len()}")
}
"#;
    std::fs::write(dir.join("cut.sq"), src).unwrap();
    let elf = dir.join("cut.elf");
    let target = if cfg!(windows) { "linux" } else { common::host_target() };
    let o = common::siq_in(&dir, &["build", "cut.sq", "--target", target, "-o", &elf.to_string_lossy()]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let script = |elf: &str, out: &str| {
        format!(
            "#!/bin/bash\n{guard}W=$(mktemp -d {base}/siq-cut.XXXXXX)\ncp {elf} $W/cut && chmod +x $W/cut\nfor mode in map copy; do\nhead -c 65536 /dev/zero | tr '\\0' 'x' > $W/data.bin\nrm -f $W/ctl; mkfifo $W/ctl\n$W/cut $W/data.bin $mode < $W/ctl > {out}/$mode.out 2> {out}/$mode.err &\npid=$!\nexec 3> $W/ctl\nn=0\nuntil grep -q ready {out}/$mode.err; do sleep 0.1; n=$((n+1)); if [ $n -gt 200 ]; then kill $pid; echo timeout > {out}/$mode.st; break; fi; done\ntruncate -s 0 $W/data.bin\necho go >&3\nexec 3>&-\nwait $pid; echo $? > {out}/$mode.st\ndone\nrm -rf $W\n",
            guard = if cfg!(windows) { "test -d /root/.siq || { echo NOT-OUR-UBUNTU; exit 9; }\nexec 8>/root/linux-slot.lock\nflock -w 3000 8 || exit 8\n" } else { "" },
            base = if cfg!(windows) { "/root" } else { "/tmp" },
        )
    };
    let out = dir.join("out");
    std::fs::create_dir_all(&out).unwrap();
    let run = if cfg!(windows) {
        let wsl = |p: &Path| {
            let s = p.to_string_lossy().replace('\\', "/");
            format!("/mnt/{}{}", s[..1].to_ascii_lowercase(), &s[2..])
        };
        let probe = Command::new("wsl").args(["-d", "Ubuntu", "--", "test", "-d", "/root/.siq"]).output();
        if !probe.is_ok_and(|o| o.status.success()) {
            let _ = std::fs::remove_dir_all(&dir);
            return;
        }
        std::fs::write(dir.join("run.sh"), script(&wsl(&elf), &wsl(&out))).unwrap();
        common::output_within(Command::new("wsl").args(["-d", "Ubuntu", "--", "bash", &wsl(&dir.join("run.sh"))]))
    } else {
        std::fs::write(dir.join("run.sh"), script(&elf.to_string_lossy(), &out.to_string_lossy())).unwrap();
        common::output_within(Command::new("bash").arg(dir.join("run.sh")))
    };
    let ran = run.unwrap();
    assert!(ran.status.success(), "{}{}", String::from_utf8_lossy(&ran.stdout), String::from_utf8_lossy(&ran.stderr));
    let read = |name: &str| std::fs::read_to_string(out.join(name)).unwrap_or_default().replace("\r\n", "\n");
    // The map: the fault is the documented clean abort.
    assert_eq!(read("map.st").trim(), "101", "{}", read("map.err"));
    assert!(read("map.err").contains("ready 120 true") && read("map.err").contains("error: invalid memory access"), "{}", read("map.err"));
    assert!(!read("map.out").contains("after"), "{}", read("map.out"));
    // The copy: the old bytes, a clean end.
    assert_eq!(read("copy.st").trim(), "0", "{}", read("copy.err"));
    assert!(read("copy.err").contains("ready 120 false") && !read("copy.err").contains("error"), "{}", read("copy.err"));
    assert_eq!(read("copy.out").trim(), "after 120 65536");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The oracle script writes the committed files again, byte for byte (skipped where there is no Python 3).
#[test]
fn the_oracle_script_writes_the_committed_files() {
    let python = ["python3", "python"].into_iter().find(|p| Command::new(p).arg("--version").output().is_ok_and(|o| o.status.success()));
    let Some(python) = python else { return };
    let dir = common::scratch("models-oracle");
    let script = common::root().join(CHECK).join("gen/make_models.py");
    let o = common::output_within(Command::new(python).arg("-I").arg(&script).arg(&dir)).unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let committed = common::root().join(CHECK);
    assert_eq!(std::fs::read(dir.join("expected.txt")).unwrap(), std::fs::read(committed.join("expected.txt")).unwrap(), "expected.txt");
    for e in std::fs::read_dir(committed.join("data")).unwrap() {
        let name = e.unwrap().file_name();
        assert_eq!(std::fs::read(dir.join("data").join(&name)).unwrap(), std::fs::read(committed.join("data").join(&name)).unwrap(), "data/{}", name.to_string_lossy());
    }
    assert_eq!(std::fs::read_dir(dir.join("data")).unwrap().count(), std::fs::read_dir(committed.join("data")).unwrap().count());
    let _ = std::fs::remove_dir_all(&dir);
}

/// The test files stay small (the whole directory is under 200 KB).
#[test]
fn the_test_files_are_small() {
    let mut total = 0;
    for e in std::fs::read_dir(common::root().join(CHECK).join("data")).unwrap() {
        total += e.unwrap().metadata().unwrap().len();
    }
    assert!(total < 200 * 1024, "{total} bytes of test files");
}

/// The header parsers are fuzzed (no input makes one trap), on the interpreter.
#[test]
fn the_header_parsers_never_trap() {
    let dir = package("models-fuzz");
    let o = common::siq_in(&dir, &["fuzz", "src/models_props.sq", "--runs", "3000", "--no-save"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    assert!(o.stdout.contains("no crash"), "{}", o.stdout);
    assert!(!o.stdout.contains("CRASH"), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The parsers over `Bytes` touch no file: they build for WebAssembly (and run, where a runtime is installed) and for a kernel, and print the same lines.
#[test]
fn the_parsers_build_for_webassembly_and_a_kernel() {
    let dir = package("models-targets");
    let wasm = dir.join("pure.wasm");
    let o = common::siq_in(&dir, &["build", "src/pure_parse.sq", "--target", "wasm", "-o", &wasm.to_string_lossy()]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let none = dir.join("pure.elf");
    let o = common::siq_in(&dir, &["build", "src/pure_parse.sq", "--target", "x86_64-none", "-o", &none.to_string_lossy()]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let o = common::siq_in(&dir, &["run", "src/pure_parse.sq"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""));
    let node_works = Command::new("node").arg("--version").output().is_ok_and(|o| o.status.success());
    if node_works {
        let script = common::root().join("compiler/tests/wasm_node.mjs");
        let ran = common::output_within(Command::new("node").arg("--no-warnings").arg(&script).arg(&wasm)).unwrap();
        assert_eq!(ran.status.code(), Some(0), "{}", String::from_utf8_lossy(&ran.stderr));
        assert_eq!(common::text(&ran.stdout), o.stdout.replace("\r\n", "\n"));
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// A program that maps a file for WebAssembly is refused or answers `Unsupported`, never a crash: the build either works (the call is `Other(.., "not supported here")`) or says E0218.
#[test]
fn mapping_on_webassembly_is_unsupported_not_a_crash() {
    let dir = common::scratch("models-wasm-map");
    let src = "use std.mmap\nfn main()!fs{\nmatch mmap.map(\"x\"){\nok(_)=>print(\"mapped\")\nerr(e)=>print(e.text())\n}\n}\n";
    std::fs::write(dir.join("m.sq"), src).unwrap();
    let wasm = dir.join("m.wasm");
    let o = common::siq_in(&dir, &["build", "m.sq", "--target", "wasm", "-o", &wasm.to_string_lossy()]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let node_works = Command::new("node").arg("--version").output().is_ok_and(|o| o.status.success());
    if node_works {
        let script = common::root().join("compiler/tests/wasm_node.mjs");
        let ran = common::output_within(Command::new("node").arg("--no-warnings").arg(&script).arg(&wasm)).unwrap();
        assert_eq!(ran.status.code(), Some(0), "{}", String::from_utf8_lossy(&ran.stderr));
        let out = common::text(&ran.stdout);
        assert!(out.starts_with("x: not supported here"), "{out}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// `examples/modelinfo` lists the tensors of both formats and prints the first values (the interpreter's tests and a native build).
#[test]
fn the_example_lists_the_tensors_and_the_first_values() {
    let dir = common::scratch("models-example");
    copy(&common::root().join("examples/modelinfo"), &dir);
    std::fs::copy(common::root().join(CHECK).join("data/tiny.gguf"), dir.join("tiny.gguf")).unwrap();
    std::fs::copy(common::root().join(CHECK).join("data/sample.safetensors"), dir.join("sample.safetensors")).unwrap();
    let t = common::siq_in(&dir, &["test", "src/main.sq"]);
    assert_eq!((t.status, t.stderr.as_str()), (0, ""), "{}", t.stdout);
    let t = common::siq_in(&dir, &["test", "src/main.sq", "--native"]);
    assert_eq!(t.status, 0, "{}\n{}", t.stdout, t.stderr);
    assert!(t.stdout.contains("3 passed, 0 failed"), "{}", t.stdout);
    let exe = dir.join(if cfg!(windows) { "modelinfo.exe" } else { "modelinfo" });
    let o = common::siq_in(&dir, &["build", "src/main.sq", "-o", &exe.to_string_lossy()]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    for (file, count, want) in [("tiny.gguf", "4", "modelinfo_tiny.txt"), ("sample.safetensors", "3", "modelinfo_sample.txt")] {
        let ran = common::output_within(Command::new(&exe).current_dir(&dir).args([file, count])).unwrap();
        assert_eq!(ran.status.code(), Some(0), "{}", String::from_utf8_lossy(&ran.stderr));
        let want = std::fs::read_to_string(common::root().join(CHECK).join(want)).unwrap().replace("\r\n", "\n");
        assert_eq!(common::text(&ran.stdout).replace("\r\n", "\n"), want, "{file}");
    }
    // a damaged file is refused with the reason and a status of 1
    let blob = std::fs::read(dir.join("sample.safetensors")).unwrap();
    std::fs::write(dir.join("cut.safetensors"), &blob[..blob.len() - 1]).unwrap();
    let ran = common::output_within(Command::new(&exe).current_dir(&dir).args(["cut.safetensors"])).unwrap();
    assert_eq!(ran.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&ran.stderr).contains("the file is cut"), "{}", String::from_utf8_lossy(&ran.stderr));
    let _ = std::fs::remove_dir_all(&dir);
}
