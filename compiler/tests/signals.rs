//! Process signals (9.7, `proc.signals()`): `signals/fake.sq` (the fake that raises a signal on demand, on the interpreter and natively),
//! `signals/real.sq` (the program takes the signals of the system and raises each on itself: Ctrl+C and Ctrl+Break on Windows, SIGINT,
//! SIGQUIT, SIGHUP and SIGTERM elsewhere) and `signals/graceful.sq` (a server stopped by the signal, its request answered, `main` returning).
//!
//! The real signals go to a program of this test only: on Windows it is started without a console window (`CREATE_NO_WINDOW`), which gives
//! it a console of its own, so that the control event, which goes to every process of a console, cannot reach this test or its parents.

mod common;

const FAKE: &str = "true\nInterrupt Hangup Break true\n3 Terminate\n2 finished\nrestored\n";

fn source(name: &str) -> String {
    std::fs::read_to_string(common::root().join("compiler/tests/signals").join(name)).unwrap().replace("\r\n", "\n")
}

#[test]
fn the_fake_raises_signals_on_the_interpreter() {
    let src: &'static str = Box::leak(source("fake.sq").into_boxed_str());
    assert_eq!(common::interp_named("t.sq", src, &[], &[]).unwrap(), FAKE);
}

#[test]
fn the_interpreter_does_not_take_signals() {
    let src: &'static str = Box::leak(source("real.sq").into_boxed_str());
    let out = common::interp_named("t.sq", src, &["interrupt"], &[]).unwrap();
    assert_eq!(out, "cannot take signals: signals need a native build (`siq build`) for Windows, Linux or macOS\n");
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
mod native {
    use super::*;
    use std::process::Command;

    fn run(exe: &std::path::Path, args: &[&str]) -> std::process::Output {
        let mut cmd = Command::new(exe);
        cmd.args(args);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        common::output_within(&mut cmd).unwrap()
    }

    fn text(o: &std::process::Output) -> String {
        format!("{}{}", String::from_utf8_lossy(&o.stdout).replace("\r\n", "\n"), String::from_utf8_lossy(&o.stderr))
    }

    #[test]
    fn the_fake_raises_signals_natively() {
        let exe = common::build_exe("t", &source("fake.sq"), &["--check-leaks"]).unwrap_or_else(|e| panic!("{e}"));
        let o = run(&exe, &[]);
        let _ = std::fs::remove_dir_all(exe.parent().unwrap());
        assert_eq!((o.status.code(), text(&o)), (Some(0), FAKE.to_string()));
    }

    #[test]
    fn the_system_signals_are_taken_and_given_back() {
        let exe = common::build_exe("t", &source("real.sq"), &["--check-leaks"]).unwrap_or_else(|e| panic!("{e}"));
        let (args, want): (&[&str], &str) = if cfg!(windows) {
            (&["interrupt", "break", "interrupt"], "ready\ninterrupt -> Interrupt\nbreak -> Break\ninterrupt -> Interrupt\npending true\nrestored\n")
        } else {
            (
                &["interrupt", "break", "hangup", "terminate", "terminate"],
                "ready\ninterrupt -> Interrupt\nbreak -> Break\nhangup -> Hangup\nterminate -> Terminate\nterminate -> Terminate\npending true\nrestored\n",
            )
        };
        let o = run(&exe, args);
        let _ = std::fs::remove_dir_all(exe.parent().unwrap());
        assert_eq!((o.status.code(), text(&o)), (Some(0), want.to_string()));
    }

    /// After `restore` the default is back: on POSIX the next SIGTERM ends the program (status 143 as the shell counts it, a signal death here).
    #[cfg(unix)]
    #[test]
    fn after_restore_the_default_action_is_back() {
        use std::os::unix::process::ExitStatusExt;
        let src = "use std.io\n@link(\"c\")\nextern\"c\"{\n@symbol(\"raise\")\nfn c_raise(sig:I32)->I32\n}\npub fn main()!io !proc !unsafe !panic{\nlet sg=proc.signals().unwrap()\nlet _r=sg.restore()\nio.print(\"restored\")\nunsafe{\nlet _x=c_raise(15.to[I32]())\n}\nio.print(\"not reached\")\n}\n";
        let exe2 = common::build_exe("u", src, &[]).unwrap_or_else(|e| panic!("{e}"));
        let o = run(&exe2, &[]);
        let _ = std::fs::remove_dir_all(exe2.parent().unwrap());
        assert_eq!(o.status.signal(), Some(15), "{}", text(&o));
        assert_eq!(text(&o), "restored\n");
    }

    /// A signal that comes in the middle of a computation leaves its frames alone: the handler runs on the stack of the program, below what it uses (on AArch64 the first signal ended the
    /// program with `invalid memory access` until 2026-12-29).
    #[cfg(unix)]
    #[test]
    fn a_signal_in_the_middle_of_a_computation_changes_nothing() {
        let src = "use std.io\nuse std.proc\nfn deep(n:Int)->Int{\nif n==0{\n0\n}else{\nlet a=n*3\nlet b=deep(n-1)\na+b+(n-a/3)\n}\n}\nfn main()!io !proc{\nvar sg=proc.signals().unwrap()\nio.print(\"ready\")\nvar wrong=0\nvar seen=0\nwhile seen<200{\nif deep(300)!=135450{\nwrong+=1\n}\nmatch sg.poll(){\nsome(_)=>seen+=1\nnone=>{}\n}\n}\nio.print(\"wrong {wrong}\")\n}\n";
        let exe = common::build_exe("busy", src, &[]).unwrap_or_else(|e| panic!("{e}"));
        let mut child = Command::new(&exe).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped()).spawn().unwrap();
        let mut out = std::io::BufReader::new(child.stdout.take().unwrap());
        let mut line = String::new();
        std::io::BufRead::read_line(&mut out, &mut line).unwrap();
        assert_eq!(line, "ready\n");
        unsafe extern "C" {
            fn kill(pid: i32, n: i32) -> i32;
        }
        let begin = std::time::Instant::now();
        let status = loop {
            if let Some(s) = child.try_wait().unwrap() {
                break s;
            }
            if begin.elapsed().as_secs() > 60 {
                let _ = child.kill();
            }
            // SIGHUP to the child of this test, which has not been waited for: the number is still its own.
            unsafe { kill(child.id() as i32, 1) };
            std::thread::sleep(std::time::Duration::from_micros(500));
        };
        let _ = std::fs::remove_dir_all(exe.parent().unwrap());
        let (mut rest, mut errors) = (String::new(), String::new());
        std::io::Read::read_to_string(&mut out, &mut rest).unwrap();
        std::io::Read::read_to_string(&mut child.stderr.take().unwrap(), &mut errors).unwrap();
        assert_eq!((status.code(), rest.as_str()), (Some(0), "wrong 0\n"), "{errors}");
    }

    #[test]
    fn a_server_ends_by_itself_on_the_signal() {
        let exe = common::build_exe("t", &source("graceful.sq"), &["--check-leaks"]).unwrap_or_else(|e| panic!("{e}"));
        let o = run(&exe, &[]);
        let _ = std::fs::remove_dir_all(exe.parent().unwrap());
        let got = text(&o);
        let lines: Vec<&str> = got.lines().collect();
        assert_eq!(o.status.code(), Some(0), "{got}");
        assert_eq!(lines, ["answer 200 hello /x", "stopping on Interrupt", "bye"], "{got}");
    }
}
