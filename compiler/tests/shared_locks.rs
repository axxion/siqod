//! K4: a `Shared` that can never be had ends the program with a `deadlock:` error, natively as on the interpreter, also when threads have been started.
//! `compiler/tests/shared_locks/*.sq` are the programs: taken again by the thread that holds it, held by threads that wait for each other's, and
//! (`no_circle`) locks that are waited for a lot and always got, where nothing may be reported.

mod common;

const HELD: &str = "error: deadlock: a `Shared` value is locked by a task that waits";

fn source(name: &str) -> String {
    std::fs::read_to_string(common::root().join(format!("compiler/tests/shared_locks/{name}.sq"))).unwrap()
}

#[test]
fn the_interpreter_refuses_a_lock_that_is_held_already() {
    let dir = common::program("again.sq", &source("again"));
    let o = common::siq_in(&dir, &["run", "again.sq"]);
    assert_eq!((o.status, o.stdout.replace("\r\n", "\n").as_str()), (101, "1\n"), "{}", o.stderr);
    assert!(o.stderr.starts_with(HELD), "{}", o.stderr);
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
mod native {
    use super::*;
    use std::process::Command;

    fn build(name: &str) -> std::path::PathBuf {
        match common::build_exe(name, &source(name), &[]) {
            Ok(p) => p,
            Err(e) => panic!("{name} did not build:\n{e}"),
        }
    }

    fn run(exe: &std::path::Path, args: &[&str], threads: Option<&str>) -> common::Out {
        let mut c = Command::new(exe);
        c.args(args);
        if let Some(t) = threads {
            c.env("SIQ_THREADS", t);
        }
        common::run_limited(c, 120)
    }

    /// On the main thread and on another one, with the trace of the program's own lines.
    #[test]
    fn a_lock_taken_again_by_its_thread() {
        for (name, printed, line) in [("again", "1\n", "at again.sq:7"), ("again_job", "", "in bump")] {
            let exe = build(name);
            let o = run(&exe, &[], None);
            assert_eq!((o.status, o.stdout.replace("\r\n", "\n").as_str()), (101, printed), "{name}: {}", o.stderr);
            assert!(o.stderr.starts_with(HELD) && o.stderr.contains(line), "{name}: {}", o.stderr);
            let _ = std::fs::remove_dir_all(exe.parent().unwrap());
        }
    }

    /// Two and more threads, up to as many as can run (64 and the main one, so every row of the table of waiting threads is used), each holding what the
    /// one before it wants: one report, whichever thread sees the circle first.
    #[test]
    fn threads_that_wait_for_each_other() {
        let exe = build("circle");
        for n in ["2", "3", "40", "65"] {
            for _ in 0..5 {
                let o = run(&exe, &[n], None);
                assert_eq!((o.status, o.stdout.as_str()), (101, ""), "{n}: {}", o.stderr);
                assert!(o.stderr.starts_with("error: deadlock: threads that hold a `Shared` value wait for each other's"), "{n}: {}", o.stderr);
                assert_eq!(o.stderr.matches("error: ").count(), 1, "{n}: {}", o.stderr);
            }
        }
        let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    }

    /// No false report, however much the threads wait.
    #[test]
    fn locks_that_are_waited_for_and_got() {
        let exe = build("no_circle");
        for threads in [None, Some("1"), Some("8"), Some("8"), Some("8")] {
            let o = run(&exe, &[], threads);
            assert_eq!((o.status, o.stdout.replace("\r\n", "\n").as_str(), o.stderr.as_str()), (0, "320000 640000\n11\n31200\n", ""), "threads {threads:?}");
        }
        let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    }

    /// A closure that runs under the lock may change an outer variable that is a number, a `Bool` or a `Char`, on several threads too.
    #[test]
    fn a_closure_under_the_lock_changes_an_outer_number() {
        let src = r#"use std.task
fn under[T](s: Shared[T], f: |T| -> ()) -> Int {
    s.read(|v| f(v))
    1
}
fn main() {
    let s = Shared.new([1, 2, 3])
    var total = 0
    var ratio = 0.0
    var long = false
    s.lock(|mut v| {
        v.push(4)
        total += v.len()
    })
    s.read(|v| {
        ratio = 1.5
        long = v.len() > 3
    })
    let _u = under(s, |v| total += v.len())
    let shared = Shared.new([10, 20])
    task.scope(|sc| {
        for t in 0..4 {
            let _h = sc.spawn(|| {
                var seen = 0
                for i in 0..200 {
                    shared.lock(|mut v| {
                        v.push(t * 1000 + i)
                        seen += 1
                    })
                    var n = 0
                    shared.read(|v| n = v.len())
                    assert(n > seen)
                }
                assert(seen == 200)
            })
        }
    })
    print("{total} {ratio} {long} {shared.read(|v| v.len())}")
}
"#;
        let exe = common::build_exe("shared_outer_var", src, &["--check-leaks"]).expect("build failed");
        for threads in [Some("1"), Some("4"), Some("4")] {
            let o = run(&exe, &[], threads);
            assert_eq!((o.status, o.stdout.replace("\r\n", "\n").as_str(), o.stderr.as_str()), (0, "8 1.5 true 802\n", ""), "threads {threads:?}");
        }
        let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    }
}

/// What holds memory could leave the lock inside an outer variable while another thread changes its count: refused, through a helper and an inner closure too.
#[test]
fn a_closure_under_the_lock_may_not_change_an_outer_value_with_memory() {
    let head = "struct P{ a:Int }\nfn under[T](s:Shared[T],f:|T|->())->Int{ s.read(|v|f(v))\n1 }\nfn main(){\nlet s=Shared.new([1,2])\nvar out:List[List[Int]]=[]\nvar t=\"a\"\nvar p=P{a:1}\n";
    for body in [
        "s.lock(|mut v|out.push(v))",
        "s.read(|v|t=\"{v}\")",
        "s.read(|v|p.a=v.len())",
        "let _u=under(s,|v|out.push(v))",
        "s.read(|v|{ [1].for_each(|_i|out.push(v)) })",
    ] {
        let codes = common::codes(&format!("{head}{body}\nprint(\"{{out}}{{t}}{{p.a}}\")\n}}\n"));
        assert!(codes.contains(&"E0483".to_string()), "{body}: {codes:?}");
    }
}

#[test]
fn shared_lock_still_rejects_mutating_receiver_with_e0484() {
    let src = r#"fn main() {
    var s = Shared.new(10)
    s.lock(|mut v| {
        s = Shared.new(v + 1)
    })
}
"#;
    let codes = common::codes(src);
    assert!(codes.contains(&"E0484".to_string()), "{codes:?}");
}
