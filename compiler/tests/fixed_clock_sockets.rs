//! 9.730: under `with time = time.fixed(ms)` the scheduler counts by the installed clock, and a wait for a socket takes real time that is added to it, so a time
//! limit that sits beside a socket wait (a `net` timeout) still comes due after the time it names, and the clock the program reads has moved by as much. Before, the
//! limit counted real time while `time.unix_millis` stood still (two clocks); a first version of the fix moved the clock only when every task waited for a timer, so
//! the limit never came due and the program hung.

mod common;

/// A server that accepts a connection and says nothing for 400 ms; the client reads with a limit of 100 ms under a clock fixed at 5,000.
const SOURCE: &str = r#"use std.io
use std.net
use std.task
use std.time
fn main() !io !net !time !async {
    let l = net.listen("127.0.0.1", 0).unwrap()
    let port = l.port()
    task.scope(|s| {
        let _srv = s.spawn(|| {
            let c = l.accept().unwrap()
            task.sleep(400)
            c.close()
        })
        with time = time.fixed(5000) {
            let c = net.connect("127.0.0.1", port).unwrap().with_timeout(100)
            let t0 = time.unix_millis()
            let r = c.read()
            print(r.is_err())
            let dt = time.unix_millis() - t0
            print(dt >= 100 and dt < 400)
        }
    })
}
"#;

#[test]
fn a_time_limit_beside_a_socket_wait_comes_due_under_a_fixed_clock() {
    let want = "true\ntrue\n";
    let i = common::interp(SOURCE).unwrap();
    assert_eq!(i.replace("\r\n", "\n"), want, "interpreter");
    #[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
    {
        let exe = common::build_exe("fixed_clock_sockets", SOURCE, &[]).unwrap();
        for threads in [None, Some("4")] {
            let mut c = std::process::Command::new(&exe);
            if let Some(t) = threads {
                c.env("SIQ_THREADS", t);
            }
            let o = common::run_limited(c, 60);
            assert_eq!((o.status, o.stdout.replace("\r\n", "\n").as_str()), (0, want), "native, threads {threads:?}: {}", o.stderr);
        }
        let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    }
}
