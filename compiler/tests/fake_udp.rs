//! Datagrams of `net.fake`: the programs of `compiler/tests/fake_udp/`. `faults.sq` shows that without faults datagrams arrive once and
//! in order and that under `siq test --sim` the seed loses, duplicates and delays them; `retry.sq` is a protocol that survives that over 200
//! seeds, and the same protocol without its duplicate check is found by the seeds; `limits.sq` is what the fake refuses or bounds. What a real
//! socket does is compared in `fake_vs_real/` and the threads of a built program are in `fake_threads.rs`.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

const NATIVE: bool = cfg!(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))));

/// A program of `compiler/tests/fake_udp/` in a scratch directory of its own.
fn program(tag: &str, name: &str) -> PathBuf {
    let dir = common::scratch(&format!("fakeudp-{tag}"));
    std::fs::copy(common::root().join("compiler/tests/fake_udp").join(name), dir.join(name)).unwrap();
    dir
}

fn sim(dir: &Path, file: &str, more: &[&str]) -> common::Out {
    common::siq_in(dir, &[&["test", file, "--sim", "--sim-runs", "200"][..], more].concat())
}

fn ways() -> Vec<&'static [&'static str]> {
    let mut w: Vec<&[&str]> = vec![&[], &["--sim-race"]];
    if NATIVE {
        w.push(&["--native"]);
    }
    w
}

#[test]
fn a_retry_protocol_survives_the_faults_of_two_hundred_seeds() {
    let dir = program("retry", "retry.sq");
    for how in ways() {
        let o = sim(&dir, "retry.sq", how);
        assert!(o.status == 0 && o.stdout.contains("1 passed, 0 failed") && o.stdout.contains("200 seeds"), "{how:?}: {}{}", o.stdout, o.stderr);
    }
}

#[test]
fn the_seeds_find_the_protocol_without_its_duplicate_check() {
    let dir = program("retry-bug", "retry.sq");
    let path = dir.join("retry.sq");
    let text = std::fs::read_to_string(&path).unwrap();
    assert_eq!(text.matches("if not seen.contains(n) {").count(), 1);
    std::fs::write(&path, text.replace("if not seen.contains(n) {", "if true {")).unwrap();
    for how in ways() {
        let o = sim(&dir, "retry.sq", how);
        assert!(o.status != 0 && o.stdout.contains("added twice"), "{how:?}: {}{}", o.stdout, o.stderr);
    }
}

#[test]
fn datagrams_arrive_once_and_in_order_without_faults_and_not_with_them() {
    let dir = program("faults", "faults.sq");
    for how in ways() {
        let o = sim(&dir, "faults.sq", how);
        assert!(o.status == 0 && o.stdout.contains("4 passed, 0 failed"), "{how:?}: {}{}", o.stdout, o.stderr);
    }
}

/// The mutant of the fault model: a fake that never loses a datagram turns `faults.sq` red. (The one that delivers a datagram twice with
/// no fault turned on is in `fake_vs_real.rs`.)
#[test]
fn a_fake_that_never_loses_a_datagram_turns_a_test_red() {
    let dir = program("noloss", "faults.sq");
    let std = dir.join("std");
    copy_tree(&common::root().join("compiler/std"), &std);
    let net = std.join("net.sq");
    let text = std::fs::read_to_string(&net).unwrap().replace("\r\n", "\n");
    let old = "if sim.chance(12){\nnet.put(own f)\nreturn ok(())\n}\nlet copies=";
    assert_eq!(text.matches(old).count(), 1, "the mutant text is not in net.sq exactly once");
    std::fs::write(&net, text.replace(old, "if false{\nnet.put(own f)\nreturn ok(())\n}\nlet copies=")).unwrap();
    let o = sim(&dir, "faults.sq", &["--std", &std.to_string_lossy()]);
    assert!(o.status != 0 && o.stdout.contains("none of 200 was lost") && o.stdout.contains("3 passed, 1 failed"), "{}{}", o.stdout, o.stderr);
}

fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let p = e.unwrap().path();
        let t = to.join(p.file_name().unwrap());
        if p.is_dir() {
            copy_tree(&p, &t);
        } else {
            std::fs::copy(&p, &t).unwrap();
        }
    }
}

/// `listen` on port 0 goes round as `udp_bind` does, passes over the ports that are held and is an error when none is free (natively:
/// the interpreter takes minutes over the listeners).
#[test]
fn the_ports_of_listen_go_round_and_run_out() {
    if !NATIVE {
        return;
    }
    let dir = program("listen-ports", "listen_ports.sq");
    let exe = dir.join(if cfg!(windows) { "p.exe" } else { "p.bin" });
    let o = common::siq_in(&dir, &["build", "listen_ports.sq", "-o", &exe.to_string_lossy()]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    let o = common::run_limited(Command::new(&exe), 120);
    let want = "ports go round 49152 65535, the held one handed out 0 times\nall taken: true\nhanded out again true\n";
    assert_eq!((o.status, o.stdout.replace("\r\n", "\n").as_str(), o.stderr.as_str()), (0, want, ""));
}

/// The library's DNS client runs on the network for tests: answered by a task of the program, asked again after a loss, over TCP when the
/// reply was cut short; under `--sim` the seed loses datagrams and asking again gets the addresses.
#[test]
fn the_dns_client_asks_a_server_of_the_program() {
    let dir = program("dns", "dns.sq");
    let o = common::siq_in(&dir, &["test", "dns.sq"]);
    assert!(o.status == 0 && o.stdout.contains("5 passed, 0 failed"), "{}{}", o.stdout, o.stderr);
    let o = common::siq_in(&dir, &["test", "dns.sq", "--sim", "--sim-runs", "100"]);
    assert!(o.status == 0 && o.stdout.contains("5 passed, 0 failed"), "{}{}", o.stdout, o.stderr);
}

/// Natively only: the interpreter takes a minute over the binds.
#[test]
fn the_ports_of_port_zero_go_round() {
    if !NATIVE {
        return;
    }
    let dir = program("ports", "ports.sq");
    let exe = dir.join(if cfg!(windows) { "p.exe" } else { "p.bin" });
    let o = common::siq_in(&dir, &["build", "ports.sq", "-o", &exe.to_string_lossy()]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    let o = common::run_limited(Command::new(&exe), 60);
    assert_eq!((o.status, o.stdout.replace("\r\n", "\n").as_str(), o.stderr.as_str()), (0, "ports go round true\n", ""));
}

#[test]
fn the_fake_bounds_its_queues_and_refuses_what_it_does_not_model() {
    let want = "held 256 256 66 2\nbroadcast err(Unsupported) err(Unsupported)\nmulticast err(Unsupported) err(Unsupported) err(Unsupported)\nshared true\nanother machine true\ndual from ::ffff:7f00:1 true\nin another network err(Other(9)) false\nafter the block err(Other(9)) false\n";
    let dir = program("limits", "limits.sq");
    let o = common::siq_in(&dir, &["run", "limits.sq"]);
    assert_eq!((o.status, o.stdout.replace("\r\n", "\n").as_str()), (0, want), "on the interpreter: {}", o.stderr);
    if NATIVE {
        let exe = dir.join(if cfg!(windows) { "p.exe" } else { "p.bin" });
        let o = common::siq_in(&dir, &["build", "--check-leaks", "limits.sq", "-o", &exe.to_string_lossy()]);
        assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
        let o = common::run_limited(Command::new(&exe), 60);
        assert_eq!((o.status, o.stdout.replace("\r\n", "\n").as_str(), o.stderr.as_str()), (0, want, ""), "natively");
    }
}
