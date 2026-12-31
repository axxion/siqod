//! A compound assignment (`xs[f()] += g()`, `g[f()][h()] -= 1`, `m[k()] *= 2`, `b.rows[i()].tags[j()] %= 3`) and a plain assignment
//! evaluate each part of their place once, left to right, before the right-hand side. The program in `tests/lib` runs a table of
//! shapes of place and operators and prints each call it makes; it must print its `.out` on every backend. So must
//! `recv_once`: the receiver of a changing method evaluates its indexes and keys once. What such a receiver would write over is
//! refused (E0452). `recv_temp` has temporaries as receivers: the value and then its indexes come once, before a `mut`
//! argument is taken.

mod common;

use std::path::Path;
use std::process::Command;

fn lf(s: &str) -> String {
    s.replace("
", "
")
}

/// The command that runs a wasm module (the module's path follows it), if there is one.
fn wasm_runtime() -> Option<Vec<String>> {
    if let Ok(cmd) = std::env::var("SIQOD_WASMTIME") {
        return Some(cmd.split_whitespace().map(String::from).collect());
    }
    let works = |cmd: &str| Command::new(cmd).arg("--version").output().is_ok_and(|o| o.status.success());
    if works("wasmtime") {
        return Some(["wasmtime", "-W", "max-wasm-stack=67108864", "--env", "PATH"].map(String::from).to_vec());
    }
    if works("node") {
        let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/wasm_node.mjs");
        return Some(vec!["node".into(), "--no-warnings".into(), script.to_string_lossy().into_owned()]);
    }
    None
}

const PROGRAMS: &[(&str, &str, &str)] = &[("compound_once", include_str!("lib/compound_once.sq"), include_str!("lib/compound_once.out")), ("recv_once", include_str!("lib/recv_once.sq"), include_str!("lib/recv_once.out")), ("recv_temp", include_str!("lib/recv_temp.sq"), include_str!("lib/recv_temp.out"))];

/// Every program prints its recorded output on the interpreter (optimized or not), natively (optimized or not, with the
/// leak check and the SIR verifier, on 1, 2 and 8 threads) and on wasm.
#[test]
fn a_compound_assignment_evaluates_its_place_once_on_every_backend() {
    let wasm = wasm_runtime();
    for (name, src, want) in PROGRAMS {
        let (src, want) = (lf(src), lf(want));
        let got = common::interp_named(&format!("{name}.sq"), &src, &[], &[]).unwrap_or_else(|e| panic!("{name}: the interpreter trapped: {e}"));
        assert_eq!(lf(&got), want, "{name}: interpreter");
        let got = common::interp_named(&format!("{name}.sq"), &src, &[], &["--no-opt"]).unwrap_or_else(|e| panic!("{name}: the interpreter trapped: {e}"));
        assert_eq!(lf(&got), want, "{name}: interpreter --no-opt");
        #[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
        for flags in [vec!["--check-leaks", "--verify"], vec!["--no-opt", "--check-leaks"]] {
            let exe = common::build_exe(name, &src, &flags).unwrap_or_else(|e| panic!("{name} {flags:?}: {e}"));
            for threads in ["1", "2", "8"] {
                let out = common::run_exe_env(&exe, &[], &[("SIQ_THREADS", threads.as_ref())]);
                assert_eq!((out.status.code(), String::from_utf8_lossy(&out.stderr).as_ref()), (Some(0), ""), "{name} {flags:?} threads={threads}");
                assert_eq!(lf(&String::from_utf8_lossy(&out.stdout)), want, "{name} {flags:?} threads={threads}");
            }
            let _ = std::fs::remove_dir_all(exe.parent().unwrap());
        }
        if let Some(cmd) = &wasm {
            let bytes = common::build_target(&format!("{name}.sq"), &src, "wasm", true).expect("it has a main").unwrap_or_else(|e| panic!("{name}: {e:?}"));
            let dir = common::scratch(&format!("compound-{name}-wasm"));
            let path = dir.join(format!("{name}.wasm"));
            std::fs::write(&path, &bytes).unwrap();
            let out = Command::new(&cmd[0]).args(&cmd[1..]).arg(&path).output().unwrap();
            let _ = std::fs::remove_dir_all(&dir);
            assert_eq!(lf(&String::from_utf8_lossy(&out.stdout)), want, "{name}: wasm: {}", String::from_utf8_lossy(&out.stderr));
        }
    }
}

/// The declarations of the programs below.
const RECV: &str = "struct P{\nn:Int\nxs:List[Int]\n}\nstruct H{\nrows:List[P]\ng:List[Int]\ncur:Int\n}\nimpl P{\nfn add(mut self,mut o:Int){\nself.n+=1\no+=10\n}\nfn eat(mut self,own o:List[P]){\nself.n+=o.len()\n}\nfn put(mut self,v:Int){\nself.n+=v\n}\nfn eat_int(mut self,own v:Int){\nself.n+=v\n}\n}\nimpl H{\nfn two(mut self){\nBODY\n}\n}\n";

/// A `mut` argument (or a variable given away) that the receiver is stored over is refused; what is read, or lies beside it, is not.
#[test]
fn a_receiver_through_an_index_is_compared_with_the_places_of_the_call() {
    let main = |body: &str| format!("{}fn ix()->Int{{\n0\n}}\nfn main(){{\nvar w=[P{{n:1,xs:[]}},P{{n:2,xs:[]}}]\nvar m:Map[Int,P]=Map.new()\nm[1]=w[0]\nvar i=0\n{body}\nprint(\"{{w[0].n}} {{m[1].n}} {{i}}\")\n}}\n", RECV.replace("BODY", "self.cur+=1"));
    for body in [
        "w[0].add(mut w[0].n)",
        "w[i].add(mut w[i].n)",
        "w[i].add(mut w[1].n)",
        "w[ix()].add(mut w[0].n)",
        "w[0].add(mut w[i].n)",
        "m[1].add(mut m[1].n)",
        "w[0].eat(own w)",
    ] {
        let (ok, text) = common::check(&main(body));
        assert!(!ok && text.contains("error[E0452]"), "{body}: {text}");
    }
    for body in [
        "w[0].add(mut w[1].n)",
        "w[i].add(mut i)",
        "w[ix()].add(mut i)",
        "w[0].put(w[0].n)",
        "w[i].put(w[1].n+i)",
        "w[0].eat_int(own w[0].n)",
        "m[1].add(mut w[0].n)",
    ] {
        let (ok, text) = common::check(&main(body));
        assert!(ok, "{body}: {text}");
    }
    for body in ["var l=[3,1]\nl[0..2].sort()", "var l=[[1]]\nl[0..1].push([2])"] {
        let (ok, text) = common::check(&main(body));
        assert!(!ok && text.contains("error[E0451]"), "{body}: {text}");
    }
    let method = |body: &str| format!("{}fn main(){{\nvar h=H{{rows:[P{{n:1,xs:[]}}],g:[0],cur:0}}\nh.two()\nprint(\"{{h.cur}}\")\n}}\n", RECV.replace("BODY", body));
    let (ok, text) = common::check(&method("self.rows[self.cur].add(mut self.rows[0].n)"));
    assert!(!ok && text.contains("error[E0452]"), "{text}");
    for body in ["self.rows[self.cur].add(mut self.cur)", "self.rows[self.g[0]].add(mut self.g[0])"] {
        let (ok, text) = common::check(&method(body));
        assert!(ok, "{body}: {text}");
    }
}
