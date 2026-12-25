//! A task that yields does not keep due timers and ready sockets waiting (`yield_timers/*.sq`).
mod common;

fn siq(args: &[&str], file: &str) -> std::process::Output {
    std::process::Command::new(common::siq())
        .args(args)
        .arg(common::root().join("compiler/tests/yield_timers").join(file))
        .output()
        .unwrap()
}

fn text(out: &std::process::Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr))
}

#[test]
fn a_yield_lets_due_timers_run() {
    for extra in [&[][..], &["--sim", "--verify"][..]] {
        let mut args = vec!["test"];
        args.extend_from_slice(extra);
        let out = siq(&args, "timers.sq");
        assert!(out.status.success(), "{extra:?}: {}", text(&out));
    }
}

#[test]
fn a_yield_lets_ready_sockets_run() {
    let out = siq(&["run"], "sockets.sq");
    assert!(out.status.success(), "{}", text(&out));
    assert!(text(&out).contains("seen while yielding: true"), "{}", text(&out));
}
