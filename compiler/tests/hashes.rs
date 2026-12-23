//! The hashes, MACs and ciphers of `std.crypto` (item 7.31): the package `tests/hashes` prints one line for each of 627 cases (`src/main.sq`: every length from 0 to 300 around
//! the blocks of SHA-256, SHA-512 and BLAKE2b, a million `a`, one MiB of data, streaming in pieces of every size, HMAC key lengths, PBKDF2, HKDF, ChaCha20, Poly1305, ChaCha20-Poly1305,
//! AES-GCM) and `expected.txt` holds the lines Python computes (`tools/gen_cases.py`: hashlib, hmac and the `cryptography` package), the same on the interpreter (the cheap
//! cases: `expected_fast.txt`), natively and on wasm.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

fn package(tag: &str) -> PathBuf {
    let dir = common::scratch(tag);
    copy(&common::root().join("compiler/tests/hashes"), &dir);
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

fn expected(file: &str) -> String {
    std::fs::read_to_string(common::root().join("compiler/tests/hashes").join(file)).unwrap().replace("\r\n", "\n")
}

fn assert_lines(out: &str, what: &str, file: &str) {
    let got = out.replace("\r\n", "\n");
    let want = expected(file);
    if got != want {
        let first = got.lines().zip(want.lines()).position(|(a, b)| a != b).unwrap_or(got.lines().count().min(want.lines().count()));
        panic!(
            "{what}: the lines differ from tests/hashes/{file}, first at line {}:\n got: {}\nwant: {}",
            first + 1,
            got.lines().nth(first).unwrap_or("(none)"),
            want.lines().nth(first).unwrap_or("(none)")
        );
    }
}

#[test]
fn the_cheap_answers_are_the_same_on_the_interpreter() {
    let dir = package("hashes-interp");
    let o = common::siq_in(&dir, &["run", "src/main.sq"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""));
    assert_lines(&o.stdout, "interpreter", "expected_fast.txt");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The committed lines are what Python computes (hashlib, hmac, `cryptography`).
#[test]
fn python_agrees_with_the_expected_lines() {
    let tools = common::root().join("compiler/tests/hashes/tools");
    for cmd in ["python3", "python"] {
        let Ok(o) = Command::new(cmd).args(["-c", "import hashlib, hmac; import cryptography.hazmat.primitives.poly1305"]).output() else { continue };
        if !o.status.success() {
            continue;
        }
        let ran = Command::new(cmd).arg(tools.join("gen_cases.py")).arg("--check").output().unwrap();
        assert!(ran.status.success(), "{}{}", String::from_utf8_lossy(&ran.stdout), String::from_utf8_lossy(&ran.stderr));
        return;
    }
    eprintln!("skipped: no Python with the cryptography package");
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_answers_are_the_same_natively_for_every_number_of_threads() {
    let dir = package("hashes-native");
    let exe = dir.join(if cfg!(windows) { "answers.exe" } else { "answers" });
    let o = common::siq_in(&dir, &["build", "src/main.sq", "-o", &exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    for threads in ["1", "8"] {
        let ran = common::output_within(Command::new(&exe).arg("full").env("SIQ_THREADS", threads)).unwrap();
        assert_eq!((ran.status.code(), String::from_utf8_lossy(&ran.stderr).into_owned()), (Some(0), String::new()), "{threads} threads");
        assert_lines(&common::text(&ran.stdout), &format!("native, {threads} threads"), "expected.txt");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// `crypto.use_hardware` reaches the instructions: `true false true` where the CPU has the SHA instructions (x86-64 natively), else `false false false`. A call with constant
/// arguments must stay a call (compile-time evaluation once turned it into a constant, and the switch did nothing).
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_switch_of_the_sha_instructions_works() {
    let dir = package("hashes-switch");
    let exe = dir.join(if cfg!(windows) { "hw.exe" } else { "hw" });
    let o = common::siq_in(&dir, &["build", "src/hw.sq", "-o", &exe.to_string_lossy()]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let ran = common::output_within(Command::new(&exe).arg("time")).unwrap();
    let have = {
        #[cfg(target_arch = "x86_64")]
        {
            is_x86_feature_detected!("sha") && is_x86_feature_detected!("sse4.1") && is_x86_feature_detected!("ssse3")
        }
        #[cfg(not(target_arch = "x86_64"))]
        {
            false
        }
    };
    let want = if have { "true false true" } else { "false false false" };
    let out = common::text(&ran.stdout);
    assert_eq!(out.lines().next().unwrap_or("").trim(), want);
    if have {
        // The portable code takes about eight times as long as the instructions: the switch is not a no-op.
        assert_eq!(out.lines().nth(1).unwrap_or("").trim(), "portable more than three times slower: true", "{out}");
    }
    // The interpreter has none.
    let o = common::siq_in(&dir, &["run", "src/hw.sq"]);
    assert_eq!((o.status, o.stdout.trim()), (0, "false false false"), "{}", o.stderr);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The machine code of the SHA-256 routine of x86-64: every kind of instruction it uses, as `objdump -M intel` reads it, is in the Linux image as these bytes (the
/// assembler of the compiler has no other reference; the bytes were read with the disassembler of the binutils).
#[test]
fn the_sha_instructions_are_encoded_as_the_reference_disassembler_reads_them() {
    let dir = package("hashes-encoding");
    let exe = dir.join("hw_linux");
    let o = common::siq_in(&dir, &["build", "src/hw.sq", "--target", "linux", "-o", &exe.to_string_lossy()]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let image = std::fs::read(&exe).unwrap();
    let has = |bytes: &[u8]| image.windows(bytes.len()).any(|w| w == bytes);
    // (the bytes, the instruction in Intel syntax)
    fn form(bytes: &'static [u8], text: &'static str) -> (&'static [u8], &'static str) {
        (bytes, text)
    }
    let forms = [
        form(&[0x0f, 0xa2], "cpuid"),
        form(&[0x0f, 0x38, 0xcb, 0xd1], "sha256rnds2 xmm2,xmm1,xmm0"),
        form(&[0x0f, 0x38, 0xcb, 0xca], "sha256rnds2 xmm1,xmm2,xmm0"),
        form(&[0x0f, 0x38, 0xcc, 0xe5], "sha256msg1 xmm4,xmm5"),
        form(&[0x0f, 0x38, 0xcd, 0xe7], "sha256msg2 xmm4,xmm7"),
        form(&[0x66, 0x41, 0x0f, 0x38, 0x00, 0xe2], "pshufb xmm4,xmm10"),
        form(&[0x66, 0x0f, 0x3a, 0x0f, 0xca, 0x08], "palignr xmm1,xmm2,0x8"),
        form(&[0x66, 0x0f, 0x3a, 0x0e, 0xd3, 0xf0], "pblendw xmm2,xmm3,0xf0"),
        form(&[0x66, 0x0f, 0x70, 0xc0, 0x0e], "pshufd xmm0,xmm0,0xe"),
        form(&[0x44, 0x0f, 0x28, 0xc1], "movaps xmm8,xmm1"),
        form(&[0xf3, 0x45, 0x0f, 0x6f, 0x97, 0x00, 0x01, 0x00, 0x00], "movdqu xmm10,XMMWORD PTR [r15+0x100]"),
    ];
    for (bytes, text) in forms {
        assert!(has(bytes), "{text}: {bytes:02x?} is not in the image");
    }
    // Where the GNU binutils are (the objdump of macOS is LLVM's and prints other text), the disassembler reads the same words.
    let gnu = Command::new("objdump").arg("--version").output().is_ok_and(|v| String::from_utf8_lossy(&v.stdout).contains("GNU"));
    if let Ok(o) = Command::new("objdump").args(["-D", "-b", "binary", "-m", "i386:x86-64", "-M", "intel"]).arg(&exe).output() {
        if gnu && o.status.success() {
            let listing = String::from_utf8_lossy(&o.stdout).into_owned();
            let squeeze = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
            let lines: Vec<String> = listing.lines().map(|l| squeeze(&l.replace(',', ", "))).collect();
            for (_, text) in forms {
                let want = squeeze(&text.replace(',', ", "));
                assert!(lines.iter().any(|l| l.ends_with(&want)), "objdump has no `{text}`");
            }
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The command that runs a `wasm` module (the module's path follows it), if there is one: `SIQOD_WASMTIME`, `wasmtime`, or node's `wasi`.
fn runtime() -> Option<Vec<String>> {
    if let Ok(cmd) = std::env::var("SIQOD_WASMTIME") {
        return Some(cmd.split_whitespace().map(String::from).collect());
    }
    let works = |cmd: &str| Command::new(cmd).arg("--version").output().is_ok_and(|o| o.status.success());
    if works("wasmtime") {
        return Some(["wasmtime", "-W", "max-wasm-stack=67108864", "--env", "PATH"].map(String::from).to_vec());
    }
    if works("node") {
        let script = common::root().join("compiler/tests/wasm_node.mjs");
        return Some(vec!["node".into(), "--no-warnings".into(), script.to_string_lossy().into_owned()]);
    }
    None
}

#[test]
fn the_answers_are_the_same_on_wasm() {
    let dir = package("hashes-wasm");
    let module = dir.join("answers.wasm");
    let o = common::siq_in(&dir, &["build", "src/main.sq", "--target", "wasm", "-o", &module.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    match runtime() {
        None => eprintln!("skipped: no WASI runtime (wasmtime or node)"),
        Some(cmd) => {
            let ran = Command::new(&cmd[0]).args(&cmd[1..]).arg(&module).arg("full").output().unwrap();
            assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()));
            assert_lines(&common::text(&ran.stdout), "wasm", "expected.txt");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The unrolled rounds in `compiler/std/crypto.sq` are what `tools/gen_crypto.py` writes (it needs only Python).
#[test]
fn the_unrolled_rounds_are_what_the_generator_writes() {
    let script = common::root().join("compiler/tests/tools/gen_crypto.py");
    for cmd in ["python3", "python"] {
        let Ok(o) = Command::new(cmd).arg("--version").output() else { continue };
        if !o.status.success() {
            continue;
        }
        let ran = Command::new(cmd).arg(&script).arg("--check").output().unwrap();
        assert!(ran.status.success(), "{}{}", String::from_utf8_lossy(&ran.stdout), String::from_utf8_lossy(&ran.stderr));
        return;
    }
    eprintln!("skipped: no Python");
}
