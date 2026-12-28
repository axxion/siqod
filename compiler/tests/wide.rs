//! The loads and stores of 2, 4 and 8 bytes at a byte index (`Bytes.read_u32_be`, `Buf.write_u64_le`, ...): at every edge of the data, on every
//! target, the result of a plain model or its trap, which names the first byte that is not there. `lib/wide_words.sq` has the values.

mod common;

use std::path::Path;
use std::process::Command;

const AT: &str = include_str!("lib/wide_at.sq");
const WORDS: &str = include_str!("lib/wide_words.sq");
const WORDS_OUT: &str = include_str!("lib/wide_words.out");

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// What `wide_at n op at` prints, or the index its trap names.
fn model(n: i64, op: usize, at: i64) -> Result<String, i64> {
    let data: Vec<u8> = (0..n).map(|i| (i * 37 + 200) as u8).collect();
    let size = [2usize, 4, 8][op % 6 / 2];
    let big = op % 2 == 0;
    if at < 0 || at >= n {
        return Err(at);
    }
    let a = at as usize;
    if a + size > data.len() {
        return Err(n);
    }
    if op < 12 {
        let mut word = data[a..a + size].to_vec();
        if big {
            word.reverse();
        }
        let v = word.iter().rev().fold(0u64, |v, &b| v << 8 | b as u64) as i64;
        return Ok(format!("{v}\n{} {}\n", hex(&data), hex(&data)));
    }
    let mut word = 0x1122334455667788u64.to_le_bytes()[..size].to_vec();
    if big {
        word.reverse();
    }
    let mut after = data.clone();
    after[a..a + size].copy_from_slice(&word);
    Ok(format!("{} {}\n", hex(&after), hex(&data)))
}

fn cases(lens: &[i64]) -> Vec<(i64, usize, i64)> {
    let mut out = vec![];
    for &n in lens {
        for op in 0..18 {
            let size = [2, 4, 8][op % 6 / 2];
            let mut ats = vec![i64::MIN, -size, -1, 0, n - size, n - size + 1, n - 1, n, i64::MAX - size + 1, i64::MAX];
            ats.sort();
            ats.dedup();
            out.extend(ats.into_iter().map(|at| (n, op, at)));
        }
    }
    out
}

fn check(lens: &[i64], what: &str, run: impl Fn(&[String]) -> (Option<i32>, String, String) + Sync) {
    let bad: Vec<String> = common::parallel(&cases(lens), |&(n, op, at)| {
        let (status, out, err) = run(&[n.to_string(), op.to_string(), at.to_string()]);
        let ok = match model(n, op, at) {
            Ok(text) => status == Some(0) && out == text,
            Err(i) => status != Some(0) && out.is_empty() && err.contains(&format!("index {i} out of bounds for length {n}\n")),
        };
        (!ok).then(|| format!("{what}: length {n}, operation {op}, at {at}: {status:?} {out}{err}"))
    })
    .into_iter()
    .flatten()
    .collect();
    assert!(bad.is_empty(), "{} wrong, first: {}", bad.len(), bad[0]);
}

fn ran(mut c: Command) -> (Option<i32>, String, String) {
    let o = common::output_within(&mut c).unwrap();
    (o.status.code(), common::text(&o.stdout), common::text(&o.stderr))
}

fn build(dir: &Path, name: &str, src: &str, target: &str) -> String {
    std::fs::write(dir.join(name), src).unwrap();
    let to = dir.join(format!("{name}.exe")).to_string_lossy().into_owned();
    let o = common::siq_in(dir, &["build", name, "--target", target, "-o", &to, "--check-leaks"]);
    assert_eq!(o.status, 0, "{target}: {}", o.stderr);
    to
}

/// Both programs built for `target` and run by `with` (nothing for the host).
fn on(target: &str, with: &[&str], lens: &[i64]) {
    let dir = common::scratch(&format!("wide-{target}"));
    let start = |file: &str| {
        let mut c = Command::new(with.first().copied().unwrap_or(file));
        if !with.is_empty() {
            c.args(&with[1..]).arg(file);
        }
        c
    };
    let words = build(&dir, "wide_words.sq", WORDS, target);
    assert_eq!(ran(start(&words)), (Some(0), WORDS_OUT.replace("\r\n", "\n"), String::new()), "{target}");
    let at = build(&dir, "wide_at.sq", AT, target);
    check(lens, target, |args| {
        let mut c = start(&at);
        c.args(args);
        ran(c)
    });
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_interpreter_agrees_with_the_model() {
    for flags in [&[][..], &["--no-opt"][..]] {
        assert_eq!(common::interp_full(WORDS, flags).unwrap(), (WORDS_OUT.replace("\r\n", "\n"), None));
    }
    let dir = common::scratch("wide-interp");
    std::fs::write(dir.join("wide_at.sq"), AT).unwrap();
    check(&[0, 3, 11], "interpreter", |args| {
        let mut all = vec!["run", "wide_at.sq", "--"];
        all.extend(args.iter().map(|s| s.as_str()));
        let o = common::siq_in(&dir, &all);
        (Some(o.status), o.stdout, o.stderr)
    });
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn native_code_agrees_with_the_model() {
    on(common::host_target(), &[], &[0, 3, 11, 20]);
}

fn there(cmd: &str) -> bool {
    Command::new(cmd).arg("--version").output().is_ok_and(|o| o.status.success())
}

#[test]
fn arm64_and_riscv64_agree_under_qemu() {
    for (target, qemu) in [("linux-arm64", "qemu-aarch64-static"), ("linux-riscv64", "qemu-riscv64-static")] {
        if there(qemu) {
            on(target, &[qemu], &[0, 3, 11]);
        } else {
            eprintln!("skipped: no {qemu} on this host");
        }
    }
}

#[test]
fn wasm_agrees_with_the_model() {
    let script = common::root().join("compiler/tests/wasm_node.mjs").to_string_lossy().into_owned();
    if there("wasmtime") {
        on("wasm", &["wasmtime"], &[0, 3, 11]);
    } else if there("node") {
        on("wasm", &["node", "--no-warnings", &script], &[3, 11]);
    } else {
        eprintln!("skipped: no WASI runtime (wasmtime or node)");
    }
}
