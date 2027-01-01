//! A channel owns what is queued in it: with its last copy go the values nobody took, and the scheduler remembers nothing about it. The programs of `channels/` run on 1, 2 and 8
//! threads, with and without the optimizer, under `--contain-traps` (where the target has it), on the interpreter, and built with `SIQ_QUARANTINE=1`, where a freed block is never used again.

#![cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

fn source(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/channels").join(name)
}

fn build(dir: &Path, name: &str, flags: &[&str], envs: &[(&str, &str)]) -> PathBuf {
    let exe = dir.join(format!("p{}.exe", flags.concat() + &envs.iter().map(|e| e.0).collect::<String>()));
    let mut c = Command::new(common::siq());
    c.arg("build").arg(source(name)).arg("-o").arg(&exe).args(["--target", common::host_target()]).args(flags);
    for (k, v) in envs {
        c.env(k, v);
    }
    let o = c.output().unwrap();
    assert!(o.status.success(), "{name} {flags:?}: {}", common::text(&o.stderr));
    exe
}

fn run(exe: &Path, args: &[&str], threads: &str) -> (Option<i32>, String) {
    let mut c = Command::new(exe);
    c.args(args).env("SIQ_THREADS", threads);
    let o = common::output_within(&mut c).unwrap();
    (o.status.code(), common::text(&o.stdout) + &common::text(&o.stderr))
}

fn everywhere(name: &str, args: &[&str]) {
    let dir = common::scratch(&format!("channels-{}", name.trim_end_matches(".sq")));
    // `--contain-traps` is for x86-64 Windows and Linux only (E0526).
    let contains = cfg!(all(target_arch = "x86_64", any(windows, target_os = "linux")));
    for flags in [&["--check-leaks"][..], &["--check-leaks", "--no-opt"], &["--check-leaks", "--contain-traps"]] {
        if !contains && flags.contains(&"--contain-traps") {
            continue;
        }
        let exe = build(&dir, name, flags, &[]);
        for threads in ["1", "2", "8"] {
            assert_eq!(run(&exe, args, threads), (Some(0), "ok\n".to_string()), "{name} {flags:?}, {threads} threads");
        }
    }
    #[cfg(target_arch = "x86_64")]
    {
        let exe = build(&dir, name, &[], &[("SIQ_QUARANTINE", "1")]);
        assert_eq!(run(&exe, args, "4"), (Some(0), "ok\n".to_string()), "{name}, quarantine");
    }
    let mut c = Command::new(common::siq());
    c.arg("run").arg(source(name)).arg("--").args(args);
    let o = common::output_within(&mut c).unwrap();
    assert_eq!((o.status.code(), common::text(&o.stdout)), (Some(0), "ok\n".to_string()), "{name}, interpreter: {}", common::text(&o.stderr));
    let _ = std::fs::remove_dir_all(&dir);
}

/// Variables, closures, structs, lists, other channels, and the frames of tasks cancelled while they waited to receive, to send and in `select`.
#[test]
fn every_holder_lets_a_channel_go() {
    everywhere("holders.sq", &["300"]);
}

/// A chain of channels, each queued in the next, is released on a bounded stack.
#[test]
fn a_long_chain_of_channels_is_released() {
    let dir = common::scratch("channels-chain");
    let exe = build(&dir, "holders.sq", &["--check-leaks"], &[]);
    assert_eq!(run(&exe, &["300000"], "1"), (Some(0), "ok\n".to_string()));
    let _ = std::fs::remove_dir_all(&dir);
}

/// Every value sent is received once or is still queued, in the order of its sender, with bounded and unbounded channels and tasks cancelled in the middle.
#[test]
fn no_value_is_lost_or_seen_twice() {
    everywhere("stress.sq", &["1", "250"]);
}

/// A server that makes a channel for every request stays as small as it was: with a heap of 8 MiB, channels left with values, closed ones and reply channels sent to
/// another task. (They did not fit when the scheduler kept a record of each.)
#[test]
#[cfg(target_arch = "x86_64")]
fn channels_leave_nothing_behind() {
    let dir = common::scratch("channels-many");
    let exe = build(&dir, "many.sq", &[], &[("SIQ_HEAP_LIMIT", "8388608")]);
    for kind in ["leave", "drained", "reply"] {
        for threads in ["1", "4"] {
            assert_eq!(run(&exe, &[kind, "300000"], threads), (Some(0), "done\n".to_string()), "{kind}, {threads} threads");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// What stays: a channel whose own queue holds it is a cycle, which `--check-leaks` reports (status 102); one that is taken out again is none.
#[test]
fn a_channel_that_holds_itself_is_a_cycle() {
    let dir = common::scratch("channels-cycle");
    let exe = build(&dir, "cycle.sq", &["--check-leaks"], &[]);
    assert_eq!(run(&exe, &["take"], "1"), (Some(0), "x\n".to_string()));
    let kept = run(&exe, &["keep"], "1");
    assert!(kept.0 == Some(102) && kept.1.contains("memory leaked"), "{kept:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The text of a channel is its number, alone and inside other values, and it implements neither `Show` nor `Eq`.
#[test]
fn a_channel_is_shown_by_its_number() {
    let src = "struct P{\na:Int\n}\nstruct H{\nc:task.Channel[P]\n}\nfn main(){\nlet d:task.Channel[||->Int]=task.channel()\nlet p:task.Channel[P]=task.channel_bounded(2)\np.send(P{a:1})\nprint(\"{d} {p} {H{c:p}} {[p]}\")\n}\n";
    let want = "task.Channel { id: 0 } task.Channel { id: 1 } H { c: task.Channel { id: 1 } } [task.Channel { id: 1 }]\n";
    assert_eq!(common::interp(src).unwrap(), want);
    let exe = common::build_exe("channel-text", src, &["--check-leaks"]).unwrap();
    assert_eq!(run(&exe, &[], "1"), (Some(0), want.to_string()));
    for (bad, code) in [("print(c.show())", "E0425"), ("print(\"{c==c}\")", "E0428")] {
        let src = format!("fn main(){{\nlet c:task.Channel[Int]=task.channel()\n{bad}\n}}\n");
        assert!(common::codes(&src).iter().any(|c| c == code), "{bad}: {:?}", common::codes(&src));
    }
}
