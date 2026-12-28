//! What replaces an effect (`with net = net.fake(..)`, `fs.memory()`, `time.fixed`, `rand.seeded`, `io.input`, `web.fake()`) is the whole
//! program's while its block runs: nothing that was opened before the block reaches the system through it, and blocks of several tasks may
//! overlap and end in any order.
//!
//! The programs of `compiler/tests/fake_overlap/` run on the interpreter and natively, on the loopback interface only, and print the same
//! lines on both. (`fake_threads.rs` has the overlap with several threads.)

mod common;

use std::path::Path;
use std::process::Command;

/// A program run both ways in a directory of its own, `input` being its standard input.
fn runs(name: &str, input: &str, want: &str) {
    let dir = common::scratch(&format!("fakeover-{name}"));
    let file = format!("{name}.sq");
    std::fs::copy(common::root().join("compiler/tests/fake_overlap").join(&file), dir.join(&file)).unwrap();
    let ran = |mut c: Command, how: &str| {
        c.current_dir(&dir);
        let o = common::out_of(common::output_within_input(&mut c, Some(input.as_bytes())).unwrap());
        assert_eq!((o.status, o.stdout.replace("\r\n", "\n").as_str(), o.stderr.as_str()), (0, want, ""), "{name} {how}");
    };
    let mut c = Command::new(common::siq());
    c.args(["run", &file]).env("SIQ_RUN_INTERPRETER", "1");
    ran(c, "on the interpreter");
    if cfg!(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux")))) {
        let exe = dir.join(if cfg!(windows) { "p.exe" } else { "p.bin" });
        let o = common::siq_in(&dir, &["build", "--check-leaks", &file, "-o", &exe.to_string_lossy()]);
        assert_eq!(o.status, 0, "{name}: {}{}", o.stdout, o.stderr);
        ran(Command::new(&exe), "natively");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The `test` of a program under `siq test --sim`, whose steps may overlap (`--sim-race`), and natively: it touches nothing real.
fn simulated(name: &str) {
    let dir = common::scratch(&format!("fakeover-sim-{name}"));
    let file = format!("{name}.sq");
    std::fs::copy(common::root().join("compiler/tests/fake_overlap").join(&file), dir.join(&file)).unwrap();
    for how in [&["--sim-race"][..], &["--native"][..], &[][..]] {
        let o = common::siq_in(&dir, &[&["test", "--sim", "--sim-runs", "20"][..], how, &[&file]].concat());
        assert!(o.status == 0 && o.stdout.contains("1 passed, 0 failed"), "{name} {how:?}: {}{}", o.stdout, o.stderr);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_block_left_before_a_later_one_leaves_that_one_in_place() {
    runs("net_overlap", "", "inside: Refused\nafter: the system\n");
    simulated("net_overlap");
}

#[test]
fn a_connection_opened_before_the_block_is_refused_inside_it() {
    runs(
        "net_tcp",
        "",
        "accept false port 0\nwrite err(Unreachable) err(Unreachable) err(Unreachable)\nread err(Unreachable) err(Unreachable)\n\
         option err(Unreachable) peer false\nport true peer true\nread ok(some(\"waiting\"))\nthe server read ok(some(\"yes\"))\nthe server read ok(none)\n",
    );
}

#[test]
fn a_datagram_socket_opened_before_the_block_is_refused_inside_it() {
    runs(
        "net_udp",
        "",
        "send err(Unreachable) err(Unreachable)\nreceive false false false\noption err(Unreachable) err(Unreachable) err(Unreachable)\n\
         the server got some(\"first\")\nthe server got some(\"second\")\n",
    );
}

#[test]
fn a_kept_http_connection_serves_the_network_it_was_made_on() {
    runs("http_pool", "", "before: real 1, kept 1\ninside one: protocol , one\ninside two: protocol , two\nafter: real 2\nthe server answered 2\n");
}

#[test]
fn the_certificates_of_the_system_are_not_read_under_a_fake_network() {
    runs("tls_roots", "", "inside: (0, false)\nthe same after: true\n");
    simulated("tls_roots");
}

#[test]
fn the_blocks_of_the_other_effects_end_in_any_order() {
    runs("other_fakes", "r1\nr2\nr3\n", "input some(\"r1\")\nfs 6 time 6 rand 6 io 6 web 6 of 6\ninput some(\"r2\") some(\"r3\")\n");
}

#[test]
fn a_replacement_is_ended_once_by_whichever_copy() {
    runs("ended_once", "r1\n", "fs true\nnet true\ntime true\nrand true\nio true some(\"r1\")\nweb true\n");
}

#[test]
fn a_file_is_refused_under_another_file_system_than_its_own() {
    runs(
        "fs_handles",
        "",
        "a file of the disk: read false write false others false\na file of the outer memory: read false write false others false\n\
         the inner memory: ok(\"inner\")\nthe outer memory: ok(\"outer\") some(\"outer\")\nthe disk: some(\"disk\") ok(\"disk\")\nopen false\n",
    );
}

/// The gate of `std.net`: a primitive that reaches the system's network is called by its `real_` function, which asks for a fake first, and by
/// nothing else of the library. A new primitive is either let through here, with the reason, or gets such a function.
#[test]
fn the_library_reaches_the_network_through_the_gate_only() {
    // Not the network: numbers, the clock, the scheduler, a source file of the compiler, the words of the fakes. And the close, which gives a handle back.
    const FREE: [&str; 14] =
        ["random", "wall", "yield", "file", "close", "fake", "set_fake", "take_fake", "put_fake", "share", "box", "unbox", "read", "udp"];
    let std_dir: &Path = &common::root().join("compiler/std");
    let net = std::fs::read_to_string(std_dir.join("net.sq")).unwrap().replace("\r\n", "\n");
    let declared: Vec<&str> = net.lines().filter_map(|l| l.trim_start_matches("pub(pkg) ").trim_start_matches("pub ").strip_prefix("fn sys_")?.split(['(', '[']).next()).collect();
    let gated: Vec<&str> = declared.iter().copied().filter(|n| !FREE.contains(n)).collect();
    assert!(gated.len() >= 18, "{gated:?}");
    let mut wrong = vec![];
    for n in &gated {
        let head = format!("fn real_{n}(");
        let body = net.split(&head).nth(1).map(|b| b.split("\n}\n").next().unwrap()).unwrap_or("");
        if !body.contains("if net.sys_fake()") || !body.contains(&format!("net.sys_{n}(")) {
            wrong.push(format!("net.sys_{n} has no `real_{n}` that asks for a fake first"));
        }
    }
    for e in std::fs::read_dir(std_dir).unwrap() {
        let path = e.unwrap().path();
        if path.extension().is_none_or(|x| x != "sq") {
            continue;
        }
        let mut inside = "";
        let text = std::fs::read_to_string(&path).unwrap();
        for (i, line) in text.lines().enumerate() {
            let code = line.split("//").next().unwrap();
            if code.contains("fn ") {
                inside = code;
            }
            for n in declared.iter().filter(|n| !FREE.contains(n) || ["read", "udp", "close"].contains(n)) {
                let mine = inside.contains(&format!("fn real_{n}(")) || (*n == "close" && inside.starts_with("fn close_socket("));
                if code.contains(&format!("net.sys_{n}(")) && !mine {
                    wrong.push(format!("{}:{}: net.sys_{n} is called outside the gate", path.file_name().unwrap().to_string_lossy(), i + 1));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
