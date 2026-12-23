//! 9.17 and 9.43: `x % 2^k == 0` as a test of the low bits (`opt.rem_test`, and `test` in the code generator), a diamond whose arms only
//! pass values on as conditional moves (`codegen.select_plan`), a product by 3, 5 or 9 that needs no flag as `lea`. `tests/lib/ifconv.out`
//! was recorded by the interpreter without the optimizer; the lines are the same on the interpreter with the optimizer and natively with
//! and without it, with the leak check. The negative numbers matter (`-3 % 2` is -1, so `x % 2 == 1` is not a test of one bit), as do the
//! edges of the types, a remainder that has other uses, diamonds with two and three differing parameters, and an arm that computes (that
//! stays a branch).

mod common;

fn lf(s: &str) -> String {
    s.replace("\r\n", "\n")
}

const SRC: &str = include_str!("lib/ifconv.sq");
const WANT: &str = include_str!("lib/ifconv.out");

#[test]
fn the_interpreter_answers_alike() {
    for flags in [vec![], vec!["--always-copy"], vec!["--no-opt"]] {
        let got = common::interp_named("ifconv.sq", &lf(SRC), &[], &flags).unwrap_or_else(|e| panic!("the interpreter trapped: {e}"));
        assert_eq!(lf(&got), lf(WANT), "{flags:?}");
    }
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_native_code_answers_alike() {
    for flags in [vec![], vec!["--check-leaks"], vec!["--no-opt"]] {
        let exe = common::build_exe("ifconv", &lf(SRC), &flags).unwrap_or_else(|e| panic!("{e}"));
        let out = common::run_exe(&exe, &[]);
        assert_eq!((out.status.code(), String::from_utf8_lossy(&out.stderr).as_ref()), (Some(0), ""), "{flags:?}");
        assert_eq!(lf(&String::from_utf8_lossy(&out.stdout)), lf(WANT), "{flags:?}");
        let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    }
}

/// The text of function `name` of `siq sir` (without the others).
fn func(text: &str, name: &str) -> String {
    let head = format!("fn {name} -> ");
    text.split("\n\n").find(|f| f.starts_with(&head)).unwrap_or_else(|| panic!("no function {name} in\n{text}")).to_string()
}

#[test]
fn a_remainder_by_a_power_of_two_against_zero_is_a_test_of_bits() {
    let dir = common::program("t.sq", &lf(SRC));
    let o = common::siq_in(&dir, &["sir", "t.sq", "--opt"]);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    let text = lf(&o.stdout);
    for name in ["ev2", "od2", "z8", "lz", "big", "br", "brk", "u8p", "i8p", "i32p", "u32p", "u64p"] {
        let f = func(&text, name);
        assert!(f.contains(" = and ") && !f.contains(" = rem "), "{name}: {f}");
    }
    // A remainder against one, against minus one (negative numbers give -1) and one that is used as a value stays a remainder.
    for name in ["one", "minus_one", "rem_used"] {
        let f = func(&text, name);
        assert!(f.contains(" = rem "), "{name}: {f}");
    }
}

const CODE: &str = "fn sel_max(a:Int,b:Int,c:Int)->Int{\nlet m=a&b\nif m>c{m}else{c}\n}\nfn sel_clamp(a:Int,lo:Int,hi:Int)->Int{\nlet v=a|1\nif v<lo{lo}else if v>hi{hi}else{v}\n}\nfn sel_flag(a:Int,b:Int)->Int{\nlet v=a^b\nif v<0{1}else{0}\n}\nfn sel_two(c:Int,a:Int,b:Int)->Int{\nvar x=a&1\nvar y=b&1\nif c>0{\nx=b\ny=a\n}\nx*7+y\n}\nfn par_branch(x:Int)->Int{\nlet y=x^5\nif y%2==0{\n1\n}else{\n2\n}\n}\nfn par_branch8(x:Int)->Int{\nlet y=x^5\nif y%8!=0{\n1\n}else{\n2\n}\n}\nfn keep_branch(a:Int,b:Int)->Int{\nlet m=a&b\nif m>0{\nm-1\n}else{\nb+1\n}\n}\nfn lea_loop(k:Int)->Int{\nvar t=k&255\nvar i=0\nwhile i<1000{\nt=(t+i*9)&65535\ni+=1\n}\nt\n}\n";

/// The bytes of function `name` in the output of `siq code`.
#[cfg(all(target_arch = "x86_64", any(windows, target_os = "linux")))]
fn bytes_of(text: &str, name: &str) -> String {
    let mut lines = text.lines();
    while let Some(l) = lines.next() {
        if l == format!("F {name}") {
            return lines.next().unwrap().to_string();
        }
    }
    panic!("no function {name} in\n{text}");
}

/// Does the hex text hold `prefix`, a REX byte (`48` to `4f`) in front of the opcode bytes `op`, and then the byte after them in `modrm`?
#[cfg(all(target_arch = "x86_64", any(windows, target_os = "linux")))]
fn has_op(hex: &str, op: &str, modrm: std::ops::RangeInclusive<u8>) -> bool {
    let b: Vec<u8> = (0..hex.len() / 2).map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap()).collect();
    let o: Vec<u8> = (0..op.len() / 2).map(|i| u8::from_str_radix(&op[2 * i..2 * i + 2], 16).unwrap()).collect();
    (0..b.len().saturating_sub(o.len() + 1)).any(|i| (0x48..=0x4f).contains(&b[i]) && b[i + 1..i + 1 + o.len()] == o[..] && modrm.contains(&b[i + 1 + o.len()]))
}

#[cfg(all(target_arch = "x86_64", any(windows, target_os = "linux")))]
#[test]
fn the_machine_code_has_the_moves_the_tests_and_the_lea() {
    let dir = common::program("t.sq", CODE);
    let o = common::siq_in(&dir, &["code", "t.sq"]);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    let text = lf(&o.stdout);
    // A conditional move is REX.W, 0F, 40 to 4F, a register pair; a test of a register against an immediate is REX.W, F7 /0.
    for name in ["sel_max", "sel_clamp", "sel_flag", "sel_two", "par_branch", "par_branch8"] {
        let hex = bytes_of(&text, name);
        let any = (0x40u8..=0x4f).any(|c| has_op(&hex, &format!("0f{c:02x}"), 0xc0..=0xff));
        assert!(any, "{name} has no cmov: {hex}");
    }
    for name in ["par_branch", "par_branch8"] {
        let hex = bytes_of(&text, name);
        assert!(has_op(&hex, "f7", 0xc0..=0xc7), "{name} has no test: {hex}");
        // The signed remainder sequence (`sar rax, 63`) is gone.
        assert!(!hex.contains("48c1f83f"), "{name} still divides: {hex}");
    }
    // An arm that computes is not speculated: the branch stays.
    let hex = bytes_of(&text, "keep_branch");
    assert!(!(0x40u8..=0x4f).any(|c| has_op(&hex, &format!("0f{c:02x}"), 0xc0..=0xff)), "keep_branch has a cmov: {hex}");
    // `i * 9` in a loop whose counter is below 1000 needs no flag: `lea r, [r + r*8]` (REX.W, 8D, ModRM with a SIB byte).
    let hex = bytes_of(&text, "lea_loop");
    assert!(has_op(&hex, "8d", 0x04..=0x3c), "lea_loop has no lea: {hex}");
    assert!(!hex.contains("6bc609") && !hex.contains("6bc609"), "lea_loop still multiplies: {hex}");
}
