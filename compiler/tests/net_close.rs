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

/// A copy of a closed socket answers as closed and a second close does not close the socket that got its number.
#[cfg(all(target_arch = "x86_64", any(windows, target_os = "linux")))]
#[test]
fn a_closed_copy_does_not_touch_a_newer_socket() {
    ends_well("reuse", 3);
}

/// A socket closed from a job on another thread while the only other thread waits for it in a poll: the close waits
/// for the poll and the waiter gets a closed error.
#[cfg(all(target_arch = "x86_64", any(windows, target_os = "linux")))]
#[test]
fn a_socket_closed_from_a_job_ends_the_wait_of_the_other_thread() {
    ends_well("threadclose", 2);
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
