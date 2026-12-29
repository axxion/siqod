//! Values that own other values, taken apart and built again (`selfhost/src/rc.sq`, `reuse.sq`, and what `codegen.sq`, `runtime.sq` and `coro.sq` do for them): random programs of
//! `fuzz/owners.py`, whose expected lines the generator works out itself. They are built with `SIQ_QUARANTINE=1`, where a freed block is filled with a pattern and never used
//! again, and `--check-leaks`: a value released too early, twice or never ends the program with another status or other lines.

#![cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", target_os = "linux")))]

mod common;

use std::path::Path;
use std::process::Command;

fn generated(what: &str, seeds: &str, flags: &[&str]) {
    let Some(py) = ["python3", "python", "py"].into_iter().find(|c| Command::new(c).arg("--version").output().is_ok_and(|o| o.status.success())) else {
        eprintln!("skipped: no python");
        return;
    };
    let work = common::scratch(&format!("owners-{what}"));
    let o = Command::new(py)
        .env("PYTHONUTF8", "1")
        .current_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fuzz"))
        .args(["owners.py", "--quarantine", "--seeds", "1", seeds])
        .args(flags)
        .arg("--siq")
        .arg(common::siq())
        .arg("--work")
        .arg(&work)
        .output()
        .unwrap();
    let out = common::text(&o.stdout) + &common::text(&o.stderr);
    assert!(o.status.success() && out.contains(&format!("{seeds} programs, 0 findings")), "{out}\n(the programs are in {})", work.display());
    let _ = std::fs::remove_dir_all(&work);
}

/// Enums, tuples, optionals, closures and lists of them in one struct, changed at any depth, with functions that borrow, change and own their parameters.
#[test]
fn values_taken_apart_and_built_again() {
    generated("values", "24", &["--boxed", "--interp"]);
}

/// The same with a wait here and there: the rounds are tasks on 1, 2 and 8 threads that hold one value, run to their end and cancelled after 0 to 23 waits.
#[test]
fn values_held_over_a_wait() {
    generated("waits", "8", &["--waits"]);
}

/// The deque, the heap, the maps, the set, the array, the buffer and its bytes, all in a struct that is copied and gone back to.
#[test]
fn containers_that_are_copied_and_changed() {
    generated("boxes", "12", &["--boxes", "--boxed", "--interp"]);
}

/// Small functions that change what they were lent and wait behind conditions and in loops, inlined under `defer`s and `with`s that read the variables: cancelled at each wait.
#[test]
fn cancelled_at_each_wait_under_a_defer() {
    generated("pads", "40", &["--pads", "--interp"]);
}

/// `SIQ_QUARANTINE` itself: a freed block is not handed out again, and a program that writes to one ends with status 103.
#[test]
fn a_write_to_a_freed_block_is_found() {
    let text = "fn main(){\nunsafe{\nlet p:Ptr[Int]=Ptr.alloc(4)\np.write(7)\np.free()\nlet q:Ptr[Int]=Ptr.alloc(4)\nprint(\"{q.addr()==p.addr()}\")\nif args().len()>0{\np.write(8)\n}\nq.free()\n}\n}\n";
    let dir = common::program("t.sq", text);
    let exe = dir.join(format!("t{}", std::env::consts::EXE_SUFFIX));
    let b = Command::new(common::siq()).current_dir(&dir).env("SIQ_QUARANTINE", "1").args(["build", "t.sq", "-o"]).arg(&exe).output().unwrap();
    assert!(b.status.success(), "{}", common::text(&b.stderr));
    let run = |args: &[&str]| {
        let o = Command::new(&exe).args(args).output().unwrap();
        (common::text(&o.stdout), common::text(&o.stderr), o.status.code())
    };
    assert_eq!(run(&[]), ("false\n".into(), "".into(), Some(0)));
    let (out, err, status) = run(&["write"]);
    assert_eq!((out.as_str(), status), ("false\n", Some(103)));
    assert!(err.contains("a freed block was changed"), "{err}");
    let _ = std::fs::remove_dir_all(&dir);
}
