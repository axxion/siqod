//! A large output of a native Linux program is never cut short: standard output may be a pipe that someone made non-blocking, and a write that finds it
//! full answers EAGAIN with nothing written. The runtime waits and writes again (the way it does for a short write), so a reader slower than the program
//! gets all of it and the program ends with status 0.

mod common;

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod linux {
    use super::common;
    use std::io::Read;
    use std::os::fd::{FromRawFd, OwnedFd};
    use std::process::{Command, Stdio};

    extern "C" {
        fn pipe(fds: *mut i32) -> i32;
        fn fcntl(fd: i32, cmd: i32, arg: i32) -> i32;
    }

    const SRC: &str = "fn main(){\nfor i in 0..60000{\nprint(\"line {i} abcdefghijklmnopqrstuvwxyz0123456789abcdefghijklmnopqrstuvwxyz0123456789abcdefghijklmnop\")\n}\n}\n";

    #[test]
    fn a_large_output_reaches_a_slow_reader_through_a_non_blocking_pipe() {
        let exe = common::build_exe("flush_native", SRC, &[]).unwrap();
        let want: String = (0..60000).map(|i| format!("line {i} abcdefghijklmnopqrstuvwxyz0123456789abcdefghijklmnopqrstuvwxyz0123456789abcdefghijklmnop\n")).collect();
        let mut fds = [0i32; 2];
        assert_eq!(unsafe { pipe(fds.as_mut_ptr()) }, 0);
        // O_NONBLOCK (04000) on the write end, which the program shares as its standard output.
        let (rd, wr) = unsafe { (OwnedFd::from_raw_fd(fds[0]), OwnedFd::from_raw_fd(fds[1])) };
        let flags = unsafe { fcntl(fds[1], 3, 0) };
        assert_eq!(unsafe { fcntl(fds[1], 4, flags | 0o4000) }, 0);
        let mut child = Command::new(&exe).stdout(Stdio::from(wr)).stderr(Stdio::piped()).spawn().unwrap();
        let mut out = std::fs::File::from(rd);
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
        if let Some(dir) = exe.parent() {
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}
