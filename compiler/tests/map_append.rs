//! `m[k] += x` of a list or a text appends to the value in place: linear, and a value or a map that another name holds is
//! unchanged.

#![cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]

mod common;

const ALIASES: &str = r#"
struct S { m: Map[Str, List[Int]] }

fn size(m: Map[Str, List[Int]]) -> Int {
    m.len()
}

fn main() !io {
    var m: Map[Str, List[Int]] = Map.new()
    m["a"] += [1]
    m["a"] += []
    m["a"] += [2, 3]
    let v = m["a"]
    let whole = m
    m["a"] += [4]
    m["a"] += m["a"]
    m["b"] += [size(m)]
    m["b"] += [m["a"].len()]
    print("{v} {whole["a"]} {m["a"]} {m["b"]}")
    var o: OrdMap[Int, Str] = OrdMap.new()
    o[1] += "x"
    let t = o[1]
    let all = o
    o[1] += "yz"
    o[1] += o[1]
    print("{t} {all[1]} {o[1]}")
    var s = S { m: Map.new() }
    s.m["k"] += [1]
    let before = s
    s.m["k"] += [2]
    print("{before.m["k"]} {s.m["k"]}")
}
"#;

#[test]
fn a_value_held_elsewhere_is_unchanged() {
    let expected = "[1, 2, 3] [1, 2, 3] [1, 2, 3, 4, 1, 2, 3, 4] [1, 8]\nx x xyzxyz\n[1] [1, 2]\n";
    let exe = common::build_exe("t", ALIASES, &["--check-leaks"]).unwrap_or_else(|e| panic!("{e}"));
    let o = common::run_exe(&exe, &[]);
    let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    assert_eq!(o.status.code(), Some(0), "{}", common::text(&o.stderr));
    assert_eq!(common::text(&o.stdout), expected);
    assert_eq!(common::interp(ALIASES).as_deref(), Ok(expected));
}

/// The lowered program appends to the value it took out of its slot.
#[test]
fn the_append_is_the_in_place_one() {
    let dir = common::program("t.sq", ALIASES);
    let o = common::siq_in(&dir, &["sir", "t.sq"]);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(o.status, 0, "{}", o.stderr);
    assert!(o.stdout.contains(".extend"), "no in-place list append in the lowered program");
}
