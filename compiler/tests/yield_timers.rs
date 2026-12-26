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

/// Two pairs of tasks that hand a value back and forth keep the ready list from ever being empty: a sleeping task and a socket waited until they
/// ended. The interpreter and a native program with one thread.
#[test]
fn busy_tasks_keep_no_timer_or_socket_waiting() {
    let want = "a timer beside busy tasks: true\na socket beside busy tasks: true\n";
    let out = siq(&["run"], "pairs.sq");
    assert!(out.status.success() && String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n") == want, "{}", text(&out));
    #[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
    {
        let source = std::fs::read_to_string(common::root().join("compiler/tests/yield_timers/pairs.sq")).unwrap();
        let exe = common::build_exe("busy-pairs", &source, &["--check-leaks"]).unwrap_or_else(|e| panic!("{e}"));
        let mut c = std::process::Command::new(&exe);
        c.env("SIQ_THREADS", "1");
        let o = common::run_limited(c, 60);
        assert_eq!((o.status, o.stdout.replace("\r\n", "\n").as_str()), (0, want), "{}", o.stderr);
        let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    }
}
