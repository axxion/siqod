//! A large output of a wasm module is never cut short: node's `wasi` writes to a pipe that is non-blocking, which answers a write that finds it full with
//! EAGAIN, and the runtime's `write_bytes` gives up on an error, so a reader slower than the module (a loaded host) used to get the first part of the
//! output and status 0. The runtime now waits 1 ms and writes again (6.x), so a runner that leaves the error to the module (`SIQ_WASM_NO_RETRY=1` for
//! `wasm_node.mjs`) gets all of it too. A few MB go through to a reader that is slow on purpose.

mod common;

use std::io::Read;
use std::process::{Command, Stdio};

const SRC: &str = "fn main(){\nfor i in 0..60000{\nprint(\"line {i} abcdefghijklmnopqrstuvwxyz0123456789abcdefghijklmnopqrstuvwxyz0123456789abcdefghijklmnop\")\n}\n}\n";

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

/// The node runner only.
fn node() -> Option<Vec<String>> {
    // `wasi.getImportObject` is node 20's.
    let new_enough = Command::new("node").arg("--version").output().is_ok_and(|o| {
        let v = common::text(&o.stdout);
        o.status.success() && v.trim_start_matches('v').split('.').next().and_then(|m| m.parse::<u32>().ok()).is_some_and(|m| m >= 20)
    });
    new_enough.then(|| {
        vec!["node".into(), "--no-warnings".into(), common::root().join("compiler/tests/wasm_node.mjs").to_string_lossy().into_owned()]
    })
}

#[test]
fn a_large_output_reaches_a_slow_reader_whole() {
    flush(false);
}

/// The runner does not write again on EAGAIN: only the runtime of the module can make the output whole.
#[test]
fn a_large_output_reaches_a_slow_reader_whole_without_the_runners_help() {
    flush(true);
}

fn flush(no_retry: bool) {
    // The hard pipe is the runner's (`wasm_node.mjs`): wasmtime would not have it.
    let Some(cmd) = (if no_retry { node() } else { runtime() }) else {
        eprintln!("skipped: no WASI runtime (wasmtime or node)");
        return;
    };
    let module = common::build_exe(if no_retry { "flush_bare" } else { "flush" }, SRC, &["--target", "wasm"]).unwrap();
    let want: String = (0..60000).map(|i| format!("line {i} abcdefghijklmnopqrstuvwxyz0123456789abcdefghijklmnopqrstuvwxyz0123456789abcdefghijklmnop\n")).collect();
    let mut child = Command::new(&cmd[0]).args(&cmd[1..]).arg(&module).env_remove("SIQ_WASM_NO_RETRY").envs(no_retry.then_some(("SIQ_WASM_NO_RETRY", "1"))).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let mut out = child.stdout.take().unwrap();
    let mut got = Vec::new();
    let mut buf = vec![0u8; 65536];
    loop {
        let n = out.read(&mut buf).unwrap();
        if n == 0 {
            break;
        }
        got.extend_from_slice(&buf[..n]);
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    let o = child.wait_with_output().unwrap();
    assert_eq!((o.status.code(), common::text(&o.stderr)), (Some(0), String::new()));
    assert_eq!(got.len(), want.len(), "the output was cut short");
    assert!(common::text(&got) == want, "the output differs");
    if let Some(dir) = module.parent() {
        let _ = std::fs::remove_dir_all(dir);
    }
}
