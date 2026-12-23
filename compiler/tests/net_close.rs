//! Closing a socket while the threads of a pool wait for sockets: no closed handle reaches a wait of the system (Windows), and no task waits for
//! a socket that was closed.

mod common;

/// Builds the program `name` of `tests/net_close` and runs it `runs` times: every run ends by itself and says `ok`.
#[cfg(all(target_arch = "x86_64", any(windows, target_os = "linux")))]
fn ends_well(name: &str, runs: usize) {
    use std::process::Command;
    let dir = common::scratch(name);
    let source = format!("{name}.sq");
    std::fs::copy(common::root().join("compiler/tests/net_close").join(&source), dir.join(&source)).unwrap();
    let exe = dir.join("run.exe");
    let o = common::siq_in(&dir, &["build", &source, "-o", &exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    for run in 0..runs {
        let ran = common::output_within(&mut Command::new(&exe)).unwrap();
        assert_eq!((ran.status.code(), common::text(&ran.stdout), common::text(&ran.stderr)), (Some(0), "ok\n".into(), String::new()), "run {run}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(all(windows, target_arch = "x86_64"))]
#[test]
fn a_socket_its_task_closes_is_not_in_a_wait_of_another_thread() {
    ends_well("owner", 8);
}

#[cfg(all(target_arch = "x86_64", any(windows, target_os = "linux")))]
#[test]
fn tasks_end_when_other_tasks_close_their_sockets() {
    ends_well("cross", 5);
}
