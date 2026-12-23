//! 9.722: the interpreter's frame has one slot for each group of values that are never alive together (`color_slots` in `selfhost/src/interp.sq`),
//! not one for each value, so a call copies a frame a quarter of the size. The parallel moves of a jump (`edge_plan`, `transfer`) are decided on
//! slots: a jump may move its arguments one at a time only when no argument sits in the slot of a parameter written before it, and a value
//! computed late may sit in the slot of a parameter that died early. `frame_slots/swaps.sq` has the shapes where that goes wrong (a swap, cycles
//! of three to five, `a=t; b=y` with `y` in the slot of `a`, more than three parameters, branches that move the same parameters in different
//! orders, nested loops, lists, texts and structs swapped and then changed in place, a recursion with five parameters) and prints the lines of
//! `swaps.out`, made by the interpreter before the change, on the interpreter with and without the optimizer and as native code. The frame
//! of a call and the limit of 12,000 calls: a recursion that never ends must trap with the same message, 11,900 calls must run.

mod common;

fn lf(s: &str) -> String {
    s.replace("\r\n", "\n")
}

const SWAPS: &str = include_str!("frame_slots/swaps.sq");
const WANT: &str = include_str!("frame_slots/swaps.out");

#[test]
fn the_interpreter_prints_the_recorded_lines() {
    for flags in [vec![], vec!["--no-opt"]] {
        let (out, trap) = common::interp_full(&lf(SWAPS), &flags).expect("it compiles");
        assert_eq!((lf(&out), trap.as_deref()), (lf(WANT), None), "{flags:?}");
    }
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn native_code_prints_the_same() {
    for (tag, flags) in [("opt", vec!["--check-leaks"]), ("noopt", vec!["--no-opt", "--check-leaks"])] {
        let exe = common::build_exe(&format!("slots_{tag}"), &lf(SWAPS), &flags).expect("it builds");
        let out = common::run_exe(&exe, &[]);
        assert_eq!(out.status.code(), Some(0), "{tag}: {}", String::from_utf8_lossy(&out.stderr));
        assert_eq!(lf(&String::from_utf8_lossy(&out.stdout)), lf(WANT), "{tag}");
        let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    }
}

/// The calls of the interpreter are counted (12,000) and each keeps a native frame of `Interp.run`: a frame that grew would turn the count into a
/// stack overflow of the host with another message, and a recursion through many slots must still end with the counter's message.
#[test]
fn the_call_limit_is_the_counters() {
    let deep = "fn f(n:Int,a:Int,b:Int,c:Int,d:Int)->Int{\nif n==0{\na+b+c+d\n}else{\nf(n-1,b,c,d,a+1)\n}\n}\nfn main(){\nprint(f(11900,1,2,3,4))\n}\n";
    let (out, trap) = common::interp_full(deep, &["--no-opt"]).expect("it compiles");
    assert_eq!((out.as_str(), trap), ("11910\n", None));
    let endless = "fn f(n:Int,a:Int,b:Int)->Int{\nf(n+1,b,a)+1\n}\nfn main(){\nprint(f(0,1,2))\n}\n";
    let (out, trap) = common::interp_full(endless, &["--no-opt"]).expect("it compiles");
    assert_eq!((out.as_str(), trap.as_deref()), ("", Some("stack overflow: recursion too deep")));
}
