//! Within a block, an operation written twice is made once: with equal constants (each use of a constant is a value of its own, so `r % 64`
//! twice was two divisions) and as a call of a pure function with the same scalars. A call with an effect stays, and a trap stays where it was.

mod common;

const SRC: &str = "use std.io

fn mix(n: Int, k: Int) -> Int {
    var x = n
    for _i in 0..k {
        x = (x * 1103515245 + 12345) % 2147483648
    }
    if x % 5 == BAD { x / 0 } else { x }
}

fn noisy(n: Int) -> Int !io {
    io.print(\"noisy {n}\")
    var x = n
    for _i in 0..n { x = (x * 31 + 7) % 1000 }
    x
}

fn work(r: Int) -> Int !io {
    let a = mix(r % 64, 16) ^ mix((r * 7) % 64, 16)
    let b = mix(r % 64, 16) & 255
    a + b + noisy(r % 3) * noisy(r % 3)
}

fn main() !io {
    var s = 0
    for r in 0..args().len() + 9 { s += work(r) }
    io.print(\"{s}\")
}
";

#[test]
fn an_equal_operation_or_pure_call_is_made_once() {
    let dir = common::program("t.sq", &SRC.replace("BAD", "7"));
    let o = common::siq_in(&dir, &["sir", "t.sq", "--opt=all"]);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let text = format!("\n{}", o.stdout.replace("\r\n", "\n"));
    let work = text.split("\nfn ").find(|f| f.starts_with("work ")).expect("`work` in the dump");
    let count = |what: &str| work.matches(what).count();
    assert_eq!((count("call mix("), count("= rem "), count("call noisy(")), (2, 3, 2), "{work}");
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux", windows))))]
#[test]
fn the_program_does_the_same() {
    for bad in ["7", "3", "1"] {
        let src = SRC.replace("BAD", bad);
        let run = |flags: &[&str]| {
            let dir = common::program("t.sq", &src);
            let mut all = vec!["run", "t.sq"];
            all.extend_from_slice(flags);
            let o = common::siq_in(&dir, &all);
            let _ = std::fs::remove_dir_all(&dir);
            (o.status == 0, o.stdout.replace("\r\n", "\n"), o.stderr.replace("\r\n", "\n"))
        };
        let want = run(&["--no-opt"]);
        assert_eq!(want.0, bad == "7", "{}", want.2);
        // The interpreter names no frame of a call that was copied into its caller.
        let opt = run(&["--opt=all"]);
        assert_eq!((opt.0, &opt.1, opt.2.lines().take(2).collect::<Vec<_>>()), (want.0, &want.1, want.2.lines().take(2).collect()));
        let exe = common::build_exe("t", &src, &["--verify"]).unwrap_or_else(|e| panic!("{e}"));
        let out = common::run_exe(&exe, &[]);
        let _ = std::fs::remove_dir_all(exe.parent().unwrap());
        let got = (out.status.code() == Some(0), common::text(&out.stdout).replace("\r\n", "\n"), common::text(&out.stderr).replace("\r\n", "\n"));
        assert_eq!(got, want, "BAD = {bad}");
    }
}
