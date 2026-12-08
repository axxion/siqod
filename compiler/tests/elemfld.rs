//! Reads and updates of the fields of the elements of a `List[Struct]` (P.6e): the optimizer's `elemfld` pass turns
//! `xs[i].f` into a load from the element and `xs[i].f = y` into an in-place store when the list and the element have no
//! other owner. A generator draws loop bodies over lists of a struct of floats and an integer (reads, `+ - * /`, aliased
//! indexes `i == j`, swaps, a copy of an element kept across an update, a list that is shared, an element that is in two
//! slots) and prints the bits of every field; the output must be the same on the interpreter (optimized and not), natively
//! (`--check-leaks`, without the pass, with every pass, `--no-opt`) and on wasm when a runtime is installed. Failing
//! programs are kept in `target/elemfld-failures` (all of them with `SIQ_ELEMFLD_KEEP=1`). `SIQ_ELEMFLD_SEED=S` and `SIQ_ELEMFLD_PROGRAMS=N` draw more.

mod common;

use common::{run_limited, siq_in, trap_message};
use std::path::Path;
use std::process::Command;

struct Rng(u64);
impl Rng {
    fn next(&mut self, n: u64) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 33) % n
    }
    fn pick<'a>(&mut self, xs: &[&'a str]) -> &'a str {
        xs[self.next(xs.len() as u64) as usize]
    }
}

const FLOATS: [&str; 3] = ["a", "b", "c"];

/// A float expression over elements named by the index expressions `idx`.
fn fexpr(r: &mut Rng, idx: &[&str], vars: &[String], depth: u32) -> String {
    if depth == 0 || r.next(3) == 0 {
        return match r.next(4) {
            0 => format!("{}.0", r.next(5) + 1),
            1 if !vars.is_empty() => vars[r.next(vars.len() as u64) as usize].clone(),
            _ => format!("xs[{}].{}", r.pick(idx), r.pick(&FLOATS)),
        };
    }
    let l = fexpr(r, idx, vars, depth - 1);
    let rr = fexpr(r, idx, vars, depth - 1);
    match r.next(5) {
        0 => format!("({l}+{rr})"),
        1 => format!("({l}-{rr})"),
        2 => format!("({l}*{rr})"),
        3 => format!("({l}/{}.5)", r.next(4) + 2),
        _ => format!("({l}*0.5-{rr})"),
    }
}

/// The statements of one loop body (`let`s first, then updates in some order).
fn body(r: &mut Rng, idx: &[&str], n: usize) -> Vec<String> {
    let mut out = vec![];
    let mut vars: Vec<String> = vec![];
    for k in 0..n {
        match r.next(10) {
            0 | 1 => {
                let v = format!("t{k}");
                out.push(format!("let {v}={}", fexpr(r, idx, &vars, 2)));
                vars.push(v);
            }
            2 => {
                let (i, f) = (r.pick(idx), r.pick(&FLOATS));
                out.push(format!("xs[{i}].{f}+={}", fexpr(r, idx, &vars, 2)));
            }
            3 => {
                let (i, f) = (r.pick(idx), r.pick(&FLOATS));
                out.push(format!("xs[{i}].{f}-={}", fexpr(r, idx, &vars, 2)));
            }
            4 | 5 => {
                let (i, f) = (r.pick(idx), r.pick(&FLOATS));
                out.push(format!("xs[{i}].{f}={}", fexpr(r, idx, &vars, 2)));
            }
            6 => {
                // a swap of one field of two elements
                let (i, j, f) = (r.pick(idx), r.pick(idx), r.pick(&FLOATS));
                out.push(format!("let s{k}=xs[{i}].{f}"));
                out.push(format!("xs[{i}].{f}=xs[{j}].{f}"));
                out.push(format!("xs[{j}].{f}=s{k}"));
            }
            7 => {
                let (i, j) = (r.pick(idx), r.pick(idx));
                out.push(format!("xs[{i}].n+=xs[{j}].n+{}", r.next(5)));
            }
            8 => {
                // a copy of an element kept across updates of it
                let (i, j, f) = (r.pick(idx), r.pick(idx), r.pick(&FLOATS));
                out.push(format!("let p{k}=xs[{i}]"));
                out.push(format!("xs[{i}].{f}=p{k}.a+p{k}.b"));
                out.push(format!("xs[{j}].c=p{k}.c*2.0+xs[{i}].{f}"));
                out.push(format!("acc+=p{k}.a"));
            }
            _ => {
                let (i, j) = (r.pick(idx), r.pick(idx));
                out.push(format!("xs[{i}].n=xs[{j}].n*3-xs[{i}].n"));
                out.push(format!("acc+=xs[{j}].{}", r.pick(&FLOATS)));
            }
        }
    }
    out
}

fn generate(seed: u64) -> String {
    let mut r = Rng(seed.wrapping_mul(0x9E3779B97F4A7C15) ^ 0xD1B54A32D192ED03);
    let mut src = String::new();
    src += "struct V{\na:Float\nb:Float\nc:Float\nn:Int\n}\n";
    src += "fn dump(tag:Str,xs:List[V]){\nvar s=\"{tag}\"\nfor x in xs{\ns+=\" {x.a.bits()} {x.b.bits()} {x.c.bits()} {x.n}\"\n}\nprint(s)\n}\n";
    let nf = 3;
    for k in 0..nf {
        let kind = r.next(4);
        let n = 3 + r.next(5) as usize;
        src += &format!("fn f{k}(mut xs:List[V])->Float{{\nvar acc=0.0\nlet m=xs.len()\n");
        match kind {
            0 => {
                src += "for i in 0..m{\nfor j in i+1..m{\n";
                for s in body(&mut r, &["i", "j", "i", "j", "0", "m-1"], n) {
                    src += &s;
                    src += "\n";
                }
                src += "}\n}\n";
            }
            1 => {
                src += "for i in 0..m{\nfor j in 0..m{\n";
                for s in body(&mut r, &["i", "j", "(i+j)%m"], n) {
                    src += &s;
                    src += "\n";
                }
                src += "}\n}\n";
            }
            2 => {
                src += "for i in 0..m{\n";
                for s in body(&mut r, &["i", "m-1-i", "0"], n) {
                    src += &s;
                    src += "\n";
                }
                src += "}\n";
            }
            _ => {
                src += "var i=0\nvar j=m-1\nwhile i<j{\n";
                for s in body(&mut r, &["i", "j"], n) {
                    src += &s;
                    src += "\n";
                }
                src += "i+=1\nj-=1\n}\n";
            }
        }
        src += "acc\n}\n";
    }
    src += "fn main(){\nvar xs:List[V]=[]\nfor k in 0..6{\nlet x=k.to[Float]()\nxs.push(V{a:x*0.37+1.0,b:x-2.5,c:0.125*x*x,n:k*7-3})\n}\n";
    // two slots that hold the same element, a second owner of the list, an element kept in a local
    src += "xs.push(xs[1])\nvar ys=xs\nlet keep=xs[2]\n";
    src += "dump(\"x0\",xs)\n";
    for k in 0..nf {
        // each function on the shared list (a copy is made), then on a list this call owns
        src += &format!("let r{k}={}f{k}(mut xs)\nprint(\"r{k} {{r{k}.bits()}}\")\ndump(\"x{}\",xs)\ndump(\"y{}\",ys)\n", "", k + 1, k);
        if r.next(2) == 0 {
            src += &format!("ys=xs\nlet q{k}=f{}(mut ys)\nprint(\"q{k} {{q{k}.bits()}}\")\ndump(\"z{k}\",ys)\ndump(\"w{k}\",xs)\n", (k + 1) % nf);
        }
    }
    src += "print(\"keep {keep.a.bits()} {keep.b.bits()} {keep.c.bits()} {keep.n}\")\n}\n";
    src
}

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

fn env_num(name: &str, default: u64) -> u64 {
    std::env::var(name).ok().and_then(|v| v.parse().ok()).unwrap_or(default)
}

fn show(o: common::Out) -> String {
    if o.status == 0 {
        o.stdout
    } else {
        format!("{}status {}: {}", o.stdout, o.status, trap_message(&o.stderr))
    }
}

/// Every backend's output of `src`, compared with the interpreter's; the problems.
fn check(tag: &str, src: &str) -> Vec<String> {
    let dir = common::scratch(&format!("elemfld{tag}"));
    std::fs::write(dir.join("p.sq"), src).unwrap();
    let mut problems = vec![];
    let reference = show(siq_in(&dir, &["run", "p.sq", "--no-opt"]));
    let mut outs: Vec<(String, String)> = vec![];
    outs.push(("interpreter".into(), show(siq_in(&dir, &["run", "p.sq"]))));
    let exe = if cfg!(windows) { "p.exe" } else { "p.out" };
    let variants: [(&str, &[&str]); 4] = [
        ("native", &["--check-leaks"]),
        ("native --no-opt", &["--no-opt", "--check-leaks"]),
        ("native without sroa", &["--opt=fold,params,branch,cfg,dce,inline,loop,pure,memo", "--check-leaks"]),
        ("native sroa only", &["--opt=fold,params,branch,cfg,dce,sroa", "--check-leaks"]),
    ];
    for (name, flags) in variants {
        let mut a = vec!["build", "p.sq", "-o", exe];
        a.extend_from_slice(flags);
        let b = siq_in(&dir, &a);
        if b.status != 0 {
            problems.push(format!("{tag}: {name} build failed: {}{}", b.stdout, b.stderr));
            continue;
        }
        let mut cmd = Command::new(dir.join(exe));
        cmd.current_dir(&dir);
        outs.push((name.to_string(), show(run_limited(cmd, 240))));
    }
    if let Some(rt) = wasm_runtime() {
        let b = siq_in(&dir, &["build", "p.sq", "--target", "wasm", "-o", "p.wasm"]);
        if b.status != 0 {
            problems.push(format!("{tag}: wasm build failed: {}{}", b.stdout, b.stderr));
        } else {
            let mut cmd = Command::new(&rt[0]);
            cmd.args(&rt[1..]).arg(dir.join("p.wasm")).current_dir(&dir);
            outs.push(("wasm".to_string(), show(run_limited(cmd, 240))));
        }
    }
    for (name, out) in outs {
        if out != reference {
            problems.push(format!("{tag}: {name} differs from the interpreter without the optimizer"));
        }
    }
    if !problems.is_empty() || std::env::var_os("SIQ_ELEMFLD_KEEP").is_some() {
        let d = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/elemfld-failures");
        let _ = std::fs::create_dir_all(&d);
        let _ = std::fs::write(d.join(format!("{tag}.sq")), src);
    }
    problems
}

#[test]
fn field_updates_of_list_elements_agree_on_every_backend() {
    let first = env_num("SIQ_ELEMFLD_SEED", 0);
    let count = env_num("SIQ_ELEMFLD_PROGRAMS", 12);
    let jobs: Vec<u64> = (first..first + count).collect();
    let problems: Vec<String> = common::parallel(&jobs, |s| check(&format!("seed{s}"), &generate(*s))).into_iter().flatten().collect();
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// An index past the end traps at the same place, with the same message, in a read, a compound update and a plain
/// update, in a loop; and a list that is shared, an element that is shared and a closure's list are not changed through
/// the other owner.
#[test]
fn out_of_range_and_sharing() {
    let src = r#"struct V{
a:Float
b:Float
n:Int
}
fn bump(mut xs:List[V],k:Int){
xs[k].a+=1.5
xs[k].n=xs[k].n*2+1
}
fn main(){
var xs:List[V]=[V{a:1.0,b:2.0,n:3},V{a:4.0,b:5.0,n:6}]
var ys=xs
bump(mut xs,1)
print("{xs[0].a} {xs[1].a} {ys[1].a} {xs[1].n} {ys[1].n}")
xs.push(xs[0])
xs[0].b=9.0
print("{xs[0].b} {xs[2].b} {xs[1].b}")
let f=||xs[1].a
xs[1].a=100.0
print("{f()} {xs[1].a}")
var zs=xs
zs[0].n+=1
zs[2].n+=10
print("{xs[0].n} {xs[2].n} {zs[0].n} {zs[2].n}")
print("{xs[1].b+xs[1].a}")
let s=Shared.new([V{a:1.0,b:1.5,n:1},V{a:2.0,b:2.5,n:2}])
let kept=s.get()
s.lock(|mut ws|{
ws[0].a+=1.5
ws[1].n=ws[0].n*7
ws[1].b=ws[0].a*2.0
})
let now=s.get()
print("{kept[0].a} {kept[1].n} {now[0].a} {now[1].n} {now[1].b}")
bump(mut xs,xs.len())
print("not reached")
}
"#;
    let dir = common::scratch("elemfld_oob");
    std::fs::write(dir.join("p.sq"), src).unwrap();
    let want = show(siq_in(&dir, &["run", "p.sq", "--no-opt"]));
    assert!(want.contains("index 3 out of bounds for length 3"), "{want}");
    assert!(!want.contains("not reached"), "{want}");
    assert_eq!(show(siq_in(&dir, &["run", "p.sq"])), want);
    let exe = if cfg!(windows) { "p.exe" } else { "p.out" };
    for flags in [vec!["--check-leaks"], vec!["--no-opt", "--check-leaks"]] {
        let mut a = vec!["build", "p.sq", "-o", exe];
        a.extend(flags);
        let b = siq_in(&dir, &a);
        assert_eq!(b.status, 0, "{}{}", b.stdout, b.stderr);
        let mut cmd = Command::new(dir.join(exe));
        cmd.current_dir(&dir);
        assert_eq!(show(run_limited(cmd, 60)), want);
    }
}

/// The classic n-body program (five bodies in a `List[Body]` of seven floats, `b[i].vx -= dx * b[j].m * mag`): the bits of both
/// energies after 2 000 steps are those the compiler before P.6e printed, on every backend and with every pass setting.
#[test]
fn nbody_gives_the_same_bits() {
    let src = include_str!("elemfld/nbody.sq");
    let want = "-0.169075164 -0.169071607 -4628112441805714397 -4628112569958665800\n";
    let dir = common::scratch("elemfld_nbody");
    std::fs::write(dir.join("p.sq"), src).unwrap();
    assert_eq!(show(siq_in(&dir, &["run", "p.sq"])), want);
    assert_eq!(show(siq_in(&dir, &["run", "p.sq", "--no-opt"])), want);
    let exe = if cfg!(windows) { "p.exe" } else { "p.out" };
    for flags in [vec!["--check-leaks"], vec!["--no-opt", "--check-leaks"], vec!["--opt=fold,params,branch,cfg,dce,inline,loop,pure,memo"]] {
        let mut a = vec!["build", "p.sq", "-o", exe];
        a.extend(flags);
        let b = siq_in(&dir, &a);
        assert_eq!(b.status, 0, "{}{}", b.stdout, b.stderr);
        let mut cmd = Command::new(dir.join(exe));
        cmd.current_dir(&dir);
        assert_eq!(show(run_limited(cmd, 60)), want);
    }
    if let Some(rt) = wasm_runtime() {
        let b = siq_in(&dir, &["build", "p.sq", "--target", "wasm", "-o", "p.wasm"]);
        assert_eq!(b.status, 0, "{}{}", b.stdout, b.stderr);
        let mut cmd = Command::new(&rt[0]);
        cmd.args(&rt[1..]).arg(dir.join("p.wasm")).current_dir(&dir);
        assert_eq!(show(run_limited(cmd, 60)), want);
    }
}

/// The optimization fires: in `advance` of the n-body program every read of a body is a `List.fld` (no check left: the loops prove the
/// index, `List.fldu`), every update a `List.setfld` (`setfldu`, and the later ones of an element `setfldr`), and no `index`,
/// `set_field` or `List.set` is left.
#[test]
fn nbody_is_made_of_field_operations() {
    let dir = common::scratch("elemfld_sir");
    std::fs::write(dir.join("p.sq"), include_str!("elemfld/nbody.sq")).unwrap();
    let o = siq_in(&dir, &["sir", "p.sq"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let from = o.stdout.find("fn advance").expect("advance");
    let rest = &o.stdout[from + 3..];
    let advance = &rest[..rest.find("\nfn ").unwrap_or(rest.len())];
    for want in ["builtin List.fldu.", "builtin List.setfldu.", "builtin List.setfldr."] {
        assert!(advance.contains(want), "no {want} in advance:\n{advance}");
    }
    for gone in ["builtin index(", "set_field", "builtin List.set("] {
        assert!(!advance.contains(gone), "{gone} is still in advance:\n{advance}");
    }
    let off = siq_in(&dir, &["sir", "p.sq", "--opt=fold,params,branch,cfg,dce"]);
    assert!(off.stdout.contains("builtin index(") && !off.stdout.contains("List.setfld"), "without sroa the old sequence stays");
}

/// Fields of every scalar kind (`Bool`, `Char`, `F32`, `U8`, `I16`, `Int`, `Float`), updated through a list that is shared with
/// another variable and through a copy of an element pushed into a second slot: every backend prints what the interpreter without
/// the optimizer prints, and that is the table below.
#[test]
fn scalar_fields_of_every_kind() {
    let src = include_str!("elemfld/kinds.sq");
    let problems = check("kinds", src);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    let dir = common::scratch("elemfld_kinds");
    std::fs::write(dir.join("p.sq"), src).unwrap();
    let want = "false z 3.0 243 93 13 0.75\nfalse z 0.4 7 -23 -14 1.5\ntrue z 6.0 246 86 40 1.0\ntrue a 1.5 240 100 4 0.5\nfalse b 0.1 1 -9 -2 1.0\n";
    assert_eq!(show(siq_in(&dir, &["run", "p.sq", "--no-opt"])), want);
}

/// The programs of the generator built for `linux-arm64` and `linux-riscv64` print the same lines under qemu-user (skipped
/// where it is missing): the in-place store, its out-of-line copy and the field loads are translated for each of them.
#[test]
fn field_updates_agree_on_arm64_and_riscv64_under_qemu() {
    for (target, names) in [("linux-arm64", ["qemu-aarch64-static", "qemu-aarch64"]), ("linux-riscv64", ["qemu-riscv64-static", "qemu-riscv64"])] {
        let Some(qemu) = names.iter().find(|n| Command::new(n).arg("--version").output().is_ok_and(|o| o.status.success())) else {
            eprintln!("skipped: no {} on this host", names[1]);
            continue;
        };
        for seed in 0..env_num("SIQ_ELEMFLD_QEMU_PROGRAMS", 4) {
            let src = generate(seed + 500);
            let dir = common::scratch(&format!("elemfld-{target}-{seed}"));
            std::fs::write(dir.join("p.sq"), &src).unwrap();
            let want = show(siq_in(&dir, &["run", "p.sq", "--no-opt"]));
            let bytes = common::build_target("p.sq", &src, target, true).expect("it has a main").unwrap_or_else(|e| panic!("{target}: {e:?}"));
            let path = dir.join("run");
            std::fs::write(&path, &bytes).unwrap();
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
            }
            let out = common::output_within(Command::new(qemu).arg(&path).env("SIQ_THREADS", "1")).unwrap();
            assert_eq!(out.status.code(), Some(0), "{target} seed {seed}: {}", String::from_utf8_lossy(&out.stderr));
            assert_eq!(String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n"), want, "{target} seed {seed} under {qemu}");
        }
    }
}
