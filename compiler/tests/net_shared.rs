//! What tasks that share one `net.Conn` get from `read_line` (`net_shared/*.sq`).

mod common;

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn tasks_that_share_a_connection_read_each_line_once_and_whole() {
    let dir = common::scratch("net-shared-lines");
    let src = std::fs::read_to_string(common::root().join("compiler/tests/net_shared/shared_lines.sq")).unwrap();
    std::fs::write(dir.join("shared.sq"), src).unwrap();
    let exe = dir.join(format!("shared{}", std::env::consts::EXE_SUFFIX));
    let o = common::siq_in(&dir, &["build", "shared.sq", "-o", &exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    for threads in ["1", "4", "4", "4", "4"] {
        let mut cmd = std::process::Command::new(&exe);
        cmd.current_dir(&dir).env("SIQ_THREADS", threads);
        let o = common::output_within(&mut cmd).unwrap();
        assert_eq!((o.status.code(), common::text(&o.stdout), common::text(&o.stderr)), (Some(0), "done\n".into(), String::new()), "SIQ_THREADS={threads}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The same over `net.fake`, where the simulator orders the tasks and, with `--sim-race`, switches between them at `Shared` operations.
#[test]
fn tasks_that_share_a_fake_connection_read_each_line_once_under_the_simulator() {
    let dir = common::scratch("net-shared-fake");
    let src = std::fs::read_to_string(common::root().join("compiler/tests/net_shared/fake_lines.sq")).unwrap();
    std::fs::write(dir.join("fake.sq"), src).unwrap();
    for args in [&["test", "fake.sq"][..], &["test", "fake.sq", "--sim", "--sim-runs", "50"], &["test", "fake.sq", "--sim", "--sim-race", "--sim-runs", "200"]] {
        let o = common::siq_in(&dir, args);
        assert_eq!(o.status, 0, "{args:?}: {}{}", o.stdout, o.stderr);
    }
    let _ = std::fs::remove_dir_all(&dir);
}
