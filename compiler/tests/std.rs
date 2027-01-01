//! The standard library: checked like user code, run on the interpreter and natively, by the compiler under
//! test (`siq check`, `siq run`, `siq build --check-leaks`).

mod common;

fn interp(src: &'static str) -> Result<String, String> {
    interp_args(src, vec![])
}

fn interp_args(src: &'static str, args: Vec<String>) -> Result<String, String> {
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    common::interp_named("t.sq", src, &args, &[])
}

fn codes(src: &str) -> Vec<String> {
    common::codes(src)
}

/// The modules of the library: the files of `compiler/std`.
fn modules() -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(common::root().join("compiler/std"))
        .unwrap()
        .filter_map(|e| {
            let p = e.unwrap().path();
            (p.extension()? == "sq").then(|| p.file_stem().unwrap().to_string_lossy().to_string())
        })
        .collect();
    names.sort();
    names
}

/// Every library module joins a program without a diagnostic (one that does not parse or check is `E0217`); the
/// core, the prelude and its traits join every program.
#[test]
fn library_modules_have_no_diagnostics() {
    let names = modules();
    assert!(names.len() >= 20, "{names:?}");
    assert_eq!(codes("fn main() {\n}\n"), Vec::<&str>::new());
    for name in names {
        if !matches!(name.as_str(), "core" | "prelude" | "prelude_traits") {
            assert_eq!(codes(&format!("use std.{name}\nfn main() {{\n}}\n")), Vec::<&str>::new(), "std.{name}");
        }
    }
}

/// `std.png` (5.6c8) against PngSuite: natively every file of `tests/png/suite` decodes to the pixels an independent
/// decoder gives (`tests/png/expected.txt`) or is refused, and what `encode` and `encode_as` write (RGBA, RGB,
/// gray, palette) reads back as the same pixels; the interpreter does the same on a sample of the files, and
/// writes the same bytes.
#[test]
fn png_reads_the_suite_and_writes_what_it_reads() {
    let dir = common::root().join("compiler/tests/png");
    let expected = std::fs::read_to_string(dir.join("expected.txt")).unwrap().replace("\r\n", "\n");
    let want: Vec<&str> = expected.lines().collect();
    assert!(want.len() >= 170 && want.iter().filter(|l| l.ends_with(" error")).count() == 14, "{} files", want.len());
    let out = common::scratch("png");
    let exe = out.join("suite.exe");
    let o = common::siq_in(&dir, &["build", "suite.sq", "-o", &exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let ran = std::process::Command::new(&exe).current_dir(&dir).output().unwrap();
    assert_eq!((ran.status.code(), String::from_utf8_lossy(&ran.stderr).into_owned()), (Some(0), String::new()));
    let native = String::from_utf8_lossy(&ran.stdout).replace("\r\n", "\n");
    let lines: Vec<&str> = native.lines().collect();
    assert_eq!(&lines[..want.len()], &want[..]);
    let tail = &lines[want.len()..];
    assert_eq!(tail.len(), 6, "{tail:?}");
    assert_eq!(tail[4], "true err(Bad(\"an image of 2 by 2 pixels with 3 bytes\"))");
    assert!(tail[5].starts_with("written 162 and ") && tail[5].ends_with(", 0 wrong"), "{}", tail[5]);
    // The interpreter (slow at this): every fortieth file, one of them written.
    let o = common::siq_in(&dir, &["run", "suite.sq", "--", "40", "1"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""));
    let interp = o.stdout.replace("\r\n", "\n");
    let got: Vec<&str> = interp.lines().collect();
    let sample: Vec<&str> = want.iter().step_by(40).copied().collect();
    assert_eq!(&got[..sample.len()], &sample[..]);
    assert_eq!(&got[sample.len()..sample.len() + 5], &tail[..5], "the interpreter writes other bytes");
    assert!(got[sample.len() + 5].starts_with("written 1 and ") && got[sample.len() + 5].ends_with(", 0 wrong"), "{}", got[sample.len() + 5]);
    let _ = std::fs::remove_dir_all(&out);
}

/// `png.decode` refuses the `PLTE` and `tRNS` chunks that the PNG specification forbids: a palette in a gray image or
/// after `tRNS` or `IDAT`, and `tRNS` beside an alpha channel, of a wrong length, twice or after `IDAT`. A suggested
/// palette in an RGB or RGBA image is allowed.
#[test]
fn png_refuses_chunks_where_none_may_be() {
    const SRC: &str = r#"use std.png
use std.hash
use std.compress

fn be(n: Int) -> Bytes {
    Bytes.of([(n >> 24) & 255, (n >> 16) & 255, (n >> 8) & 255, n & 255])
}

fn chunk(tag: Str, body: Bytes) -> Bytes {
    let named = tag.to_bytes().plus(body)
    Bytes.join_all([be(body.len()), named, be(hash.crc32_bytes(named))])
}

fn zeros(n: Int) -> Bytes {
    var b: List[Int] = []
    for _ in 0..n {
        b.push(0)
    }
    Bytes.of(b)
}

// A 1 by 1 image of the colour type `kind`, `before` ahead of the pixels and `after` behind them.
fn try_one(name: Str, kind: Int, before: List[(Str, Int)], after: List[(Str, Int)]) {
    let row = match kind {
        2 => 4
        4 => 3
        6 => 5
        _ => 2
    }
    var parts = [Bytes.of([137, 80, 78, 71, 13, 10, 26, 10]), chunk("IHDR", Bytes.join_all([be(1), be(1), Bytes.of([8, kind, 0, 0, 0])]))]
    for (tag, n) in before {
        parts.push(chunk(tag, zeros(n)))
    }
    parts.push(chunk("IDAT", compress.zlib(zeros(row))))
    for (tag, n) in after {
        parts.push(chunk(tag, zeros(n)))
    }
    parts.push(chunk("IEND", zeros(0)))
    match png.decode(Bytes.join_all(parts)) {
        ok(_) => print("{name}: ok")
        err(e) => print("{name}: {e.text()}")
    }
}

fn main() {
    try_one("rgb with a suggested palette", 2, [("PLTE", 3), ("tRNS", 6)], [])
    try_one("rgba with a suggested palette", 6, [("PLTE", 3)], [])
    try_one("gray with tRNS", 0, [("tRNS", 2)], [])
    try_one("palette with tRNS", 3, [("PLTE", 6), ("tRNS", 1)], [])
    try_one("palette in gray", 0, [("PLTE", 3)], [])
    try_one("palette in gray with alpha", 4, [("PLTE", 3)], [])
    try_one("two palettes", 2, [("PLTE", 3), ("PLTE", 3)], [])
    try_one("palette after tRNS", 2, [("tRNS", 6), ("PLTE", 3)], [])
    try_one("palette after IDAT", 2, [], [("PLTE", 3)])
    try_one("tRNS in rgba", 6, [("tRNS", 2)], [])
    try_one("tRNS in gray with alpha", 4, [("tRNS", 2)], [])
    try_one("gray tRNS of 1 byte", 0, [("tRNS", 1)], [])
    try_one("rgb tRNS of 2 bytes", 2, [("tRNS", 2)], [])
    try_one("more alphas than colours", 3, [("PLTE", 3), ("tRNS", 2)], [])
    try_one("tRNS before the palette", 3, [("tRNS", 1), ("PLTE", 3)], [])
    try_one("two tRNS", 0, [("tRNS", 2), ("tRNS", 2)], [])
    try_one("tRNS after IDAT", 0, [], [("tRNS", 2)])
}
"#;
    let want = "rgb with a suggested palette: ok\n\
rgba with a suggested palette: ok\n\
gray with tRNS: ok\n\
palette with tRNS: ok\n\
palette in gray: PNG: a `PLTE` chunk in a gray image\n\
palette in gray with alpha: PNG: a `PLTE` chunk in a gray image\n\
two palettes: PNG: a `PLTE` chunk after another `PLTE`, `tRNS` or `IDAT` chunk\n\
palette after tRNS: PNG: a `PLTE` chunk after another `PLTE`, `tRNS` or `IDAT` chunk\n\
palette after IDAT: PNG: a `PLTE` chunk after another `PLTE`, `tRNS` or `IDAT` chunk\n\
tRNS in rgba: PNG: a `tRNS` chunk in an image with an alpha channel\n\
tRNS in gray with alpha: PNG: a `tRNS` chunk in an image with an alpha channel\n\
gray tRNS of 1 byte: PNG: a `tRNS` chunk of 1 bytes\n\
rgb tRNS of 2 bytes: PNG: a `tRNS` chunk of 2 bytes\n\
more alphas than colours: PNG: a `tRNS` chunk of 2 bytes\n\
tRNS before the palette: PNG: a `tRNS` chunk of 1 bytes\n\
two tRNS: PNG: a `tRNS` chunk after another `tRNS` or `IDAT` chunk\n\
tRNS after IDAT: PNG: a `tRNS` chunk after another `tRNS` or `IDAT` chunk\n";
    assert_eq!(interp(SRC).unwrap(), want);
}

const MATH: &str = "use std.io\nuse std.math\npub fn main() !io !panic {\n    io.print(\"{math.min(3, 9)} {math.max(3, 9)} {math.min(\"b\", \"a\")} {math.clamp(15, 0, 10)}\")\n    io.print(\"{math.gcd(-1071, 462)} {math.pow(3, 13)} {math.abs(-7)}\")\n    let r = math.sqrt(2.0)\n    io.print(\"{r > 1.414 and r < 1.415} {math.PI > 3.14}\")\n}\n";

#[test]
fn math_module() {
    assert_eq!(interp(MATH).unwrap(), "3 9 a 10\n21 1594323 7\ntrue true\n");
}

/// `Int.div_euclid` and `Int.rem_euclid` (9.451): the remainder is never negative whatever the signs; `/` and `%` truncate toward zero;
/// a zero divisor panics as `/` does. `Str.int()` of a text that is no number stays 0 and never panics (the library reads text from the
/// network with it); `parse_int` and `int_or` are the forms that say so.
#[test]
fn euclidean_division_and_the_total_int_of_text() {
    const SRC: &str = "fn main() {\n    print(\"{(-7).div_euclid(3)} {(-7).rem_euclid(3)} {7.div_euclid(-3)} {7.rem_euclid(-3)} {(-7).div_euclid(-3)} {(-7).rem_euclid(-3)}\")\n    print(\"{(-7) / 3} {(-7) % 3} {6.div_euclid(3)} {6.rem_euclid(3)} {(-6).rem_euclid(3)} {5.rem_euclid(-1)}\")\n    print(\"{\"\".int()} {\"12\".int()} {\"-5\".int()} {\"abc\".int()} {\"1 2\".int()} {\"abc\".int_or(9)} {\"abc\".parse_int().is_none()}\")\n}\n";
    let want = "-3 2 -2 1 3 2\n-2 -1 2 0 0 0\n0 12 -5 0 0 9 true\n";
    assert_eq!(interp(SRC).unwrap(), want);
    #[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
    assert_eq!(stdout(&native(SRC)), want);
    assert!(interp("fn main() {\n    var d = 0\n    print(5.div_euclid(d))\n}\n").is_err());
    assert!(interp("fn main() {\n    var d = 0\n    print(5.rem_euclid(d))\n}\n").is_err());
}

#[test]
fn option_and_result_methods() {
    let out = interp("use std.io\nfn half(n: Int) -> Opt[Int] {\n    if n % 2 == 0 { some(n / 2) } else { none }\n}\npub fn main() !io !panic {\n    let a = half(10).unwrap()\n    let b = half(3).unwrap_or(-1)\n    let c = half(3).ok_or(\"odd\")\n    io.print(\"{a} {b} {half(4).is_some()} {half(5).is_none()} {c.is_err()} {c.ok().is_none()}\")\n}\n").unwrap();
    assert_eq!(out, "5 -1 true true true true\n");
    let err = interp("pub fn main() !panic {\n    let x: Opt[Int] = none\n    let _y = x.unwrap()\n}\n").unwrap_err();
    assert_eq!(err, "called `unwrap` on `none`");
}

#[test]
fn unknown_members_and_effects() {
    let d = common::check_json("use std.io\npub fn main() !io {\n    io.pritn(\"x\")\n}\n");
    // By position: the `!io` that nothing performs now (W0006), then the unknown member.
    let unknown = d.iter().find(|d| d.get("code").and_then(|c| c.as_str()) == Some("E0209")).unwrap_or_else(|| panic!("no E0209"));
    assert_eq!(common::first_fix(unknown), "print");
    // `io.print` performs `!stdio`: a `pub fn` declares it, `main` has it inferred whether or not it is `pub`.
    assert_eq!(codes("use std.io\npub fn f() {\n    io.print(\"x\")\n}\n"), vec!["E0440"]);
    assert!(codes("use std.io\npub fn main() {\n    io.print(\"x\")\n}\n").is_empty());
    // Library code is checked but never reported against the user's file.
    assert!(codes("pub fn main() {\n}\n").is_empty());
}

/// A private `main` takes the effects it performs whatever its list says; a `pub` one declares them all; the failure
/// of a `unwrap` in a function that does not declare `!panic` says what `!panic` is; `xs.map(_ * _)` says that each
/// `_` is a parameter.
#[test]
fn friction_diagnostics_explain_themselves() {
    assert!(codes("use std.task\nfn main() !async {\n    print(1)\n}\n").is_empty());
    // `main` is inferred, `pub` or not; another `pub` function declares them all.
    assert!(codes("use std.task\npub fn main() !async {\n    print(1)\n}\n").is_empty());
    assert!(codes("pub fn f() !async {\n    print(1)\n}\n").iter().any(|c| c == "E0440"));
    let notes = |src: &str| -> String { common::check_json(src).iter().map(|d| d.to_json()).collect::<Vec<_>>().join(" ") };
    let panic = notes("pub fn f(x: Opt[Int]) -> Int !io {\n    x.unwrap()\n}\n");
    // `!panic` is inferred and never required in a signature (6.1k): a panic is a bug, not a capability.
    assert!(!panic.contains("E0440"), "{panic}");
    let under = notes("pub fn f(xs: List[Int]) -> List[Int] {\n    xs.map(_ * _)\n}\n");
    assert!(under.contains("E0400") && under.contains("each `_` in a call argument is a new parameter"), "{under}");
    assert!(codes("pub fn f(xs: List[Int]) -> Int {\n    xs.fold(0, _ + _)\n}\n").is_empty());
    // A local named like a function of the module.
    assert!(codes("pub fn total(xs: List[Int]) -> Int {\n    xs.sum()\n}\npub fn show(total: Int) -> Int {\n    let count = total + 1\n    count\n}\n").is_empty());
    // A name bound again is a new local (6.1o).
    assert!(codes("pub fn f() -> Int {\n    let a = 1\n    let a = a + 2\n    a\n}\n").is_empty());
}

#[test]
fn files_and_environment() {
    let dir = common::tmp_base().join(format!("siqod-fs-{}", std::process::id())).display().to_string().replace('\\', "/");
    let src = format!(
        "use std.io\nuse std.fs\nuse std.env\npub fn main() !io !fs !env !panic {{\n    let d = \"{dir}\"\n    fs.create_dir(\"{{d}}/sub\").unwrap()\n    fs.write_text(\"{{d}}/a.txt\", \"one\").unwrap()\n    fs.append_text(\"{{d}}/a.txt\", \" two\").unwrap()\n    io.print(fs.read_text(\"{{d}}/a.txt\").unwrap())\n    io.print(\"{{fs.exists(\"{{d}}/a.txt\")}} {{fs.list_dir(d).unwrap().len()}}\")\n    for name in fs.list_dir(d).unwrap() {{\n        io.print(name)\n    }}\n    fs.remove(\"{{d}}/a.txt\").unwrap()\n    match fs.read_text(\"{{d}}/a.txt\") {{\n        ok(_) => io.print(\"still there\")\n        err(fs.Err.NotFound(p)) => io.print(\"gone {{p == \"{{d}}/a.txt\"}}\")\n        err(_) => io.print(\"other error\")\n    }}\n    fs.remove(\"{{d}}/sub\").unwrap()\n    fs.remove(d).unwrap()\n    io.print(\"{{fs.exists(d)}} {{env.args()}} {{env.get(\"PATH\").is_some()}} {{env.get(\"SIQOD_UNSET_VARIABLE\").is_none()}}\")\n}}\n"
    );
    let out = interp_args(Box::leak(src.into_boxed_str()), vec!["x".into(), "y z".into()]).unwrap();
    assert_eq!(out, "one two\ntrue 2\na.txt\nsub\ngone true\nfalse [\"x\", \"y z\"] true true\n");
}

#[test]
fn file_effects_are_checked() {
    assert_eq!(codes("use std.fs\npub fn f() -> Bool {\n    fs.exists(\"x\")\n}\n"), vec!["E0440"]);
    assert_eq!(codes("use std.env\npub fn f() -> Int !env {\n    env.args().len()\n}\n"), Vec::<&str>::new());
    assert_eq!(codes("use std.fs\npub fn f(e: fs.Error) {\n}\n"), vec!["E0209"]);
    // Aliases work for functions, types and patterns; the library keeps its own names.
    let aliased = "use std.fs as files\npub fn f() -> Bool !fs {\n    let r: Res[Str, files.Err] = files.read_text(\"x\")\n    match r {\n        err(files.Err.NotFound(_)) => true\n        _ => false\n    }\n}\n";
    assert_eq!(codes(aliased), Vec::<&str>::new());
}

/// Build `src` with leak checks, run it, return the process output.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
fn native(src: &str) -> std::process::Output {
    native_args(src, &[])
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
fn native_args(src: &str, args: &[&str]) -> std::process::Output {
    let path = common::build_exe("t", src, &["--check-leaks"]).unwrap_or_else(|e| panic!("{e}"));
    let out = common::run_exe(&path, args);
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
    out
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
fn stdout(out: &std::process::Output) -> String {
    String::from_utf8_lossy(&out.stdout).replace("
", "
")
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn library_runs_natively() {
    let out = native("use std.io
use std.math
fn half(n: Int) -> Opt[Int] {
    if n % 2 == 0 { some(n / 2) } else { none }
}
pub fn main() !io !panic {
    io.print(\"{math.gcd(-1071, 462)} {math.pow(3, 13)} {math.max(4, 2)} {half(10).unwrap()} {half(3).unwrap_or(-1)}\")
    io.print(\"{math.sqrt(16.0) == 4.0}\")
    let _boom = half(1).expect(\"odd input\")
}
");
    assert_eq!(stdout(&out), "21 1594323 4 5 -1
true
");
    assert_eq!(out.status.code(), Some(101));
    assert_eq!(String::from_utf8_lossy(&out.stderr).lines().next(), Some("error: odd input"));
}

const MAPS: &str = "use std.io\npub fn main() !io !panic {\n    var m: Map[Str, Int] = Map.new()\n    let a = m.insert(\"pear\", 3)\n    let _b = m.insert(\"apple\", 1)\n    let c = m.insert(\"pear\", 5)\n    io.print(\"{a.is_none()} {c.unwrap()} {m.len()} {m.get(\"pear\").unwrap()} {m.contains(\"fig\")}\")\n    for (k, v) in m.entries() {\n        io.print(\"{k}={v}\")\n    }\n    let r = m.remove(\"apple\")\n    io.print(\"{r.unwrap()} {m.len()} {m.remove(\"apple\").is_none()}\")\n    var s: Set[Int] = Set.new()\n    let x = s.insert(4)\n    let y = s.insert(2)\n    let z = s.insert(4)\n    io.print(\"{x} {y} {z} {s.len()} {s.contains(2)} {s.remove(9)} {s.remove(2)} {s.to_list()[0]}\")\n}\n";
const MAPS_OUT: &str = "true 3 2 5 false\napple=1\npear=5\n1 1 true\ntrue true false 2 true false true 4\n";

#[test]
fn maps_and_sets() {
    assert_eq!(interp(MAPS).unwrap(), MAPS_OUT);
}

/// Map and Set with Str and Int keys, natively and without leaks.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn maps_and_sets_natively() {
    let out = native(MAPS);
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(stdout(&out), MAPS_OUT);
    // Heap values: replaced and removed elements are released.
    const NAMES: &str = "use std.io
pub fn main() !io !panic {
    var m: Map[Int, Str] = Map.new()
    let _a = m.insert(2, \"two\")
    let _b = m.insert(1, \"one\")
    let old = m.insert(2, \"zwei\")
    let shared = m.values()
    let gone = m.remove(1)
    io.print(\"{old.unwrap()} {gone.unwrap()} {m.get(2).unwrap()} {shared[0]} {shared[1]} {m.len()}\")
}
";
    assert_eq!(interp(NAMES).unwrap(), "two one zwei one zwei 1
");
    let out = native(NAMES);
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(stdout(&out), "two one zwei one zwei 1
");
    let out = native("use std.io
pub fn main() !io !panic {
    var xs = [1, 2]
    xs.insert(5, 9)
}
");
    assert_eq!(out.status.code(), Some(101));
    assert_eq!(String::from_utf8_lossy(&out.stderr).lines().next(), Some("error: index 5 out of bounds for length 2"));
}

/// File and environment operations give the same results natively and on the interpreter.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn files_and_environment_natively() {
    let dir = common::tmp_base().join(format!("siqod-native-fs-{}", std::process::id())).display().to_string().replace('\\', "/");
    let src = format!(
        r#"use std.io
use std.fs
use std.env
pub fn main() !io !fs !env !panic {{
    let d = "{dir}"
    fs.create_dir("{{d}}/sub/deep").unwrap()
    fs.create_dir("{{d}}/sub").unwrap()
    fs.write_text("{{d}}/b.txt", "héllo").unwrap()
    fs.append_text("{{d}}/b.txt", " wörld").unwrap()
    fs.write_text("{{d}}/a.txt", "").unwrap()
    io.print(fs.read_text("{{d}}/b.txt").unwrap())
    io.print("{{fs.read_text("{{d}}/a.txt").unwrap().len()}} {{fs.exists("{{d}}/b.txt")}} {{fs.exists("{{d}}/zzz")}}")
    let names = fs.list_dir(d).unwrap()
    io.print("{{names.len()}} {{names[0]}} {{names[1]}} {{names[2]}}")
    match fs.read_text("{{d}}/zzz") {{
        ok(_) => io.print("found")
        err(fs.Err.NotFound(p)) => io.print("missing {{p == "{{d}}/zzz"}}")
        err(_) => io.print("other")
    }}
    match fs.list_dir("{{d}}/zzz") {{
        ok(_) => io.print("listed")
        err(fs.Err.NotFound(_)) => io.print("no dir")
        err(_) => io.print("other")
    }}
    match fs.remove("{{d}}/sub") {{
        ok(_) => io.print("removed")
        err(_) => io.print("not empty")
    }}
    fs.remove("{{d}}/sub/deep").unwrap()
    fs.remove("{{d}}/sub").unwrap()
    fs.remove("{{d}}/a.txt").unwrap()
    fs.remove("{{d}}/b.txt").unwrap()
    fs.remove(d).unwrap()
    io.print("{{fs.exists(d)}}")
    for a in env.args() {{
        io.print("[{{a}}]")
    }}
    io.print("{{env.get("PATH").is_some()}} {{env.get("SIQOD_UNSET_VARIABLE").is_none()}}")
}}
"#
    );
    let src: &'static str = Box::leak(src.into_boxed_str());
    let args = ["x", "y z", "", "q\"uote", "back\\slash\\", "tab\there"];
    let expected = interp_args(src, args.iter().map(|a| a.to_string()).collect()).unwrap();
    assert_eq!(
        expected,
        "héllo wörld\n0 true false\n3 a.txt b.txt sub\nmissing true\nno dir\nnot empty\nfalse\n[x]\n[y z]\n[]\n[q\"uote]\n[back\\slash\\]\n[tab\there]\ntrue true\n"
    );
    let out = native_args(src, &args);
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(stdout(&out), expected);
}

#[test]
fn foreign_declarations_and_pointers() {
    // Foreign functions keep the symbol's spelling; calls need `unsafe` and declare `!ffi !unsafe`.
    let ok = "@link(\"kernel32\")\nextern \"c\" {\n    fn GetTickCount64() -> U64\n}\npub fn ticks() -> U64 !ffi !unsafe {\n    unsafe {\n        GetTickCount64()\n    }\n}\n";
    assert_eq!(codes(ok), Vec::<&str>::new());
    assert_eq!(codes("extern \"c\" {\n    fn labs(x: I32) -> I32\n}\npub fn f() -> I32 !ffi !unsafe {\n    labs(-1)\n}\n"), vec!["E0441"]);
    // Built-in names cannot be rebound.
    assert!(codes("pub fn f() -> Int {\n    let none = 1\n    none\n}\n").iter().any(|c| c == "E0201"));
    // ... but `todo`, `unreachable`, `size_of` and `type_info` may name a local (6.1r: a02#3 kept its work list in `var todo`).
    assert_eq!(codes("pub fn f() -> Int {\n    let todo = 1\n    let unreachable = 2\n    todo + unreachable\n}\n"), Vec::<&str>::new());
    // Pointers: associated functions of a built-in type.
    let out = interp("use std.io\npub fn main() !io {\n    let p: Ptr[U8] = Ptr.null()\n    io.print(\"{p.is_null()} {p.addr()}\")\n}\n").unwrap();
    assert_eq!(out, "true 0\n");
    assert!(!codes("pub fn f() {\n    let _p: Ptr[U8] = Ptr.nul()\n}\n").is_empty());
}

/// The interpreter checks raw memory: bounds, use after free, double free.
#[test]
fn raw_memory_errors_trap() {
    let run = |body: &str| {
        let src = format!("pub fn main() !unsafe {{\n    unsafe {{\n{body}    }}\n}}\n");
        interp(Box::leak(src.into_boxed_str())).unwrap_err()
    };
    assert!(run("        let p: Ptr[I32] = Ptr.alloc(2)\n        let _x = p.offset(2).read()\n").starts_with("invalid memory access"));
    assert!(run("        let p: Ptr[I32] = Ptr.alloc(1)\n        p.free()\n        let _x = p.read()\n").starts_with("use of freed memory"));
    assert_eq!(run("        let p: Ptr[U8] = Ptr.alloc(1)\n        p.free()\n        p.free()\n"), "double free");
    assert!(run("        let p: Ptr[U8] = Ptr.null()\n        let _x = p.read()\n").starts_with("invalid memory access"));
    // A type with no form in raw memory is found by the check, before anything runs.
    assert_eq!(codes("pub fn main() !unsafe {\n    unsafe {\n        let p: Ptr[List[Int]] = Ptr.alloc(1)\n        p.free()\n    }\n}\n"), vec!["E0307"]);
}

#[test]
fn c_layout_needs_c_fields() {
    assert_eq!(codes("@layout(c)\nstruct S {\n    name: Str\n    n: I32\n}\n"), vec!["E0307"]);
    assert_eq!(codes("@layout(c)\nstruct S[T] {\n    n: I32\n}\n"), vec!["E0307"]);
    assert!(codes("@layout(c)\nstruct S {\n    p: Ptr[U8]\n    n: I32\n    ok: Bool\n}\n").is_empty());
}

/// Found by the generation benchmark: assignments as match arms, and explicit
/// generic arguments on a method whose receiver calls other methods.
#[test]
fn benchmark_findings() {
    let out = interp("use std.io\nenum Op {\n    Add(Int)\n    Sub(Int)\n}\npub fn main() !io {\n    var total = 0\n    for op in [Op.Add(5), Op.Sub(2), Op.Add(10)] {\n        match op {\n            Add(n) => total += n\n            Sub(n) => total -= n\n        }\n    }\n    let s = \"x42\"\n    let f = s[1..s.len()].parse_int().unwrap_or(0).to[Float]()\n    io.print(\"{total} {f == 42.0}\")\n}\n").unwrap();
    assert_eq!(out, "13 true\n");
}

/// Float text is the shortest round-tripping form, as Rust's `{:?}` writes
/// it, for random bit patterns across the whole range.
#[test]
fn floats_show_like_rust() {
    let mut state = 0x9E37_79B9_7F4A_7C15u64;
    let mut next = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    let mut values: Vec<f64> = (0..40).map(|_| f64::from_bits(next())).filter(|x| x.is_finite()).collect();
    values.extend([0.1, 1e16, 9007199254740993.0, 1e-4, 9.999999999999999e-5, 5e-324, 2.2250738585072014e-308]);
    let mut src = String::from("use std.io\npub fn main() !io {\n");
    for x in &values {
        src.push_str(&format!("    io.print(\"{{{x:?}}}\")\n"));
    }
    src.push_str("}\n");
    let out = interp(Box::leak(src.into_boxed_str())).unwrap();
    let want: String = values.iter().map(|x| format!("{x:?}\n")).collect();
    assert_eq!(out, want);
}

#[test]
fn time_module() {
    let out = interp("use std.io\nuse std.time as clock\npub fn main() !io !time {\n    let d = clock.Duration.from_secs(3).minus(clock.Duration.from_millis(250))\n    let start = clock.now()\n    io.print(\"{d.millis()} {d.secs()} {d.nanos()} {clock.elapsed(start).nanos() >= 0}\")\n}\n").unwrap();
    assert_eq!(out, "2750 2 2750000000 true\n");
    assert_eq!(codes("use std.time\npub fn f() -> Int {\n    time.unix_millis()\n}\n"), vec!["E0440"]);
    assert!(codes("use std.time\npub fn f() -> Int {\n    time.Duration.from_secs(1).millis()\n}\n").is_empty());
}

/// `Str.parse_float` on the interpreter: correctly rounded, strict syntax.
#[test]
fn parse_float_rounds_correctly() {
    let mut src = String::from("use std.io\npub fn main() !io {\n");
    let cases = ["0.1", "9007199254740993", "2.4703282292062328e-324", "1.7976931348623158e308", "123.456e-7", ".5", "5.", "-0", "1e400"];
    for c in cases {
        src.push_str(&format!("    io.print(\"{{\"{c}\".parse_float().unwrap_or(0.0).bits()}}\")\n"));
    }
    for bad in ["", "-", "e5", "1e", "1.2.3", "inf", "NaN", "0x10", "1 "] {
        src.push_str(&format!("    io.print(\"{{\"{bad}\".parse_float().is_none()}}\")\n"));
    }
    src.push_str("}\n");
    let out = interp(Box::leak(src.into_boxed_str())).unwrap();
    let mut want: String = cases.iter().map(|c| format!("{}\n", c.parse::<f64>().unwrap().to_bits() as i64)).collect();
    want.push_str(&"true\n".repeat(9));
    assert_eq!(out, want);
}

/// JSON has no infinity and no NaN: `parse` refuses a number that overflows a double, `print` and `encode` write `null`
/// for a `Number` that is not finite, `try_print` and `try_encode` give `Shape(path, ..)`; the finite extremes and
/// `-0.0` survive a round trip.
#[test]
fn json_refuses_to_lose_a_non_finite_number() {
    let out = interp(r##"use std.io
use std.json

@derive(Eq, Show, Json)
struct P {
    hp: Float
    tags: List[Float]
}

fn show(text: Str) !io {
    match json.parse(text) {
        ok(v) => {
            let out = json.print(v)
            let same = match json.parse(out) {
                ok(w) => w == v
                err(_) => false
            }
            io.print("{text} -> {out} {same}")
        }
        err(e) => io.print("{text} -> error {e}")
    }
}

pub fn main() !io {
    for t in ["1e308", "5e-324", "-0.0", "-0", "1e400", "-1e400", "1.7976931348623157e308", "1.7976931348623159e308", "0.1", "[1, 2e999]"] {
        show(t)
    }
    let big = json.Value.Number(1.0 / 0.0)
    io.print(json.print(big))
    io.print(json.try_print(big).show())
    let v = json.Value.Items([json.Value.Integer(1), json.Value.Fields([("a", json.Value.Number(0.0 - 1.0 / 0.0))])])
    io.print(json.print(v))
    io.print(json.try_print(v).show())
    let nan = json.Value.Fields([("x", json.Value.Items([json.Value.Number(0.0), json.Value.Number(math.nan())]))])
    io.print(json.try_print(nan).show())
    io.print(json.try_print(json.Value.Number(1e308)).show())
    io.print(json.encode(P { hp: math.nan(), tags: [1.5] }))
    let z = 0.0 * -1.0
    let text = json.encode(P { hp: 2.5, tags: [1.5, z] })
    io.print(text)
    match json.decode[P](text) {
        ok(p) => io.print("{p.tags[1].bits()}")
        err(e) => io.print("{e}")
    }
    io.print(json.try_encode(P { hp: 2.5, tags: [1.5, 5e-324] }).show())
    io.print(json.try_encode(P { hp: 2.5, tags: [1.5, math.inf()] }).show())
}
"##).unwrap();
    assert_eq!(out, r##"1e308 -> 1e308 true
5e-324 -> 5e-324 true
-0.0 -> -0.0 true
-0 -> 0 true
1e400 -> error Syntax(0, "a number below 1.8e308 in size (JSON has no infinity)")
-1e400 -> error Syntax(0, "a number below 1.8e308 in size (JSON has no infinity)")
1.7976931348623157e308 -> 1.7976931348623157e308 true
1.7976931348623159e308 -> error Syntax(0, "a number below 1.8e308 in size (JSON has no infinity)")
0.1 -> 0.1 true
[1, 2e999] -> error Syntax(4, "a number below 1.8e308 in size (JSON has no infinity)")
null
err(Shape("$", "a finite number (JSON has no infinity and no NaN)"))
[1,{"a":null}]
err(Shape("$[1].a", "a finite number (JSON has no infinity and no NaN)"))
err(Shape("$.x[1]", "a finite number (JSON has no infinity and no NaN)"))
ok("1e308")
{"hp":null,"tags":[1.5]}
{"hp":2.5,"tags":[1.5,-0.0]}
-9223372036854775808
ok("{\"hp\":2.5,\"tags\":[1.5,5e-324]}")
err(Shape("$.tags[1]", "a finite number (JSON has no infinity and no NaN)"))
"##);
}

/// `@derive(Json)`: structs and enums round-trip; missing optional fields are
/// `none`; shape errors give the path.
#[test]
fn json_derive_round_trips() {
    assert_eq!(interp("use std.io\nuse std.json\n\n@derive(Eq, Show, Json)\nstruct User {\n    id: Int\n    name: Str\n    email: Opt[Str]\n    tags: List[Str]\n}\n\n@derive(Eq, Show, Json)\nenum Shape {\n    Dot\n    Circle(Float)\n    Rect { w: Int, h: Int }\n}\n\npub fn main() !io !panic {\n    let u = User { id: 7, name: \"Ada\", email: none, tags: [\"a\", \"b\"] }\n    let text = json.encode(u)\n    io.print(text)\n    let back: User = json.decode(text).unwrap()\n    io.print(\"{back == u}\")\n    let shapes = [Shape.Dot, Shape.Circle(1.5), Shape.Rect { w: 2, h: 3 }]\n    let st = json.encode(shapes)\n    io.print(st)\n    let again: List[Shape] = json.decode(st).unwrap()\n    io.print(\"{again == shapes}\")\n    let partial: User = json.decode(\"\\{\\\"id\\\": 1, \\\"name\\\": \\\"x\\\", \\\"tags\\\": []}\").unwrap()\n    io.print(\"{partial.email.is_none()}\")\n    match json.decode[User](\"\\{\\\"id\\\": 1.5, \\\"name\\\": \\\"x\\\", \\\"tags\\\": []}\") {\n        ok(_) => io.print(\"accepted\")\n        err(json.Err.Shape(at, want)) => io.print(\"{at}: {want}\")\n        err(_) => io.print(\"syntax\")\n    }\n    match json.decode[List[Int]](\"[1, \\\"two\\\"]\") {\n        ok(_) => io.print(\"accepted\")\n        err(json.Err.Shape(at, want)) => io.print(\"{at}: {want}\")\n        err(_) => io.print(\"syntax\")\n    }\n}\n").unwrap(), "{\"id\":7,\"name\":\"Ada\",\"email\":null,\"tags\":[\"a\",\"b\"]}\ntrue\n[\"Dot\",{\"Circle\":1.5},{\"Rect\":{\"w\":2,\"h\":3}}]\ntrue\ntrue\n$.id: an integer that fits in Int\n$[1]: a number\n");
}

#[test]
fn prelude_names_need_no_import() {
    let src = "fn main() {\n    let given = args()\n    print(\"{given.len()} {\"12\".int_or(0) + \"x\".int_or(5)} {\"2.5\".float_or(0.0)}\")\n    io.print(\"io\")\n    let all = env.args()\n    print(\"{all.len()}\")\n}\n";
    let out = interp_args(src, vec!["a".into(), "b".into()]).unwrap();
    assert_eq!(out, "2 17 2.5\nio\n2\n");
}

/// 9.862 (b), settled: `use std.X` is not required. A call or a type written `mod.name` links the module; the few that a word alone
/// would link by mistake (`tensor`, and a type of `sqlite` or `ws` with no call of an entry point) are E0200 and `siq fix` adds the line.
#[test]
fn a_library_module_needs_no_use_except_where_e0200_inserts_it() {
    assert_eq!(codes("pub fn f(_v: toml.Value) {}\nfn main() {\n    print(sqlite.open(\"x\").is_ok())\n    print(semver.parse(\"1.0.0\").is_ok())\n}\n"), Vec::<String>::new());
    for src in ["fn main() {\n    print(tensor.from_list([1.0], [1]).is_ok())\n}\n", "fn f(_d: sqlite.Db) {}\nfn main() {}\n"] {
        assert_eq!(codes(src), vec!["E0200"], "{src}");
        let dir = common::program("t.sq", src);
        let out = common::siq_in(&dir, &["fix", "t.sq"]);
        let said = format!("{}{}", out.stdout, out.stderr);
        assert!(said.contains("0 errors left"), "{said}");
        assert!(std::fs::read_to_string(dir.join("t.sq")).unwrap().starts_with("use std."));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[test]
fn a_program_may_define_or_bind_prelude_names() {
    // A function of the same name replaces the prelude's, and a local may take its name.
    let src = "fn print(n: Int) {\n    io.print(\"n={n}\")\n}\n\nfn main() {\n    let args = 3\n    print(args)\n}\n";
    assert_eq!(interp(src).unwrap(), "n=3\n");
}

const HELPERS: &str = "fn main() {\n    let xs = [3, 1, 2, 3, 1]\n    print(\"{xs.sum()} {xs.min().unwrap()} {xs.max().unwrap()} {xs.unique().join(\",\")} {xs.reversed().join(\",\")}\")\n    print(\"{xs.sorted().join(\",\")} {xs.count(|x| x == 3)} {xs.fold(0, |a, x| a * 2 + x)} {xs.first().unwrap()} {xs.last().unwrap()}\")\n    print(\"{\"h\u{e9}llo\".rev()} {10.bin()} {255.hex()} {(0 - 5).bin()} {0.bin()} {xs.index_of(2).unwrap()} {xs.enumerate().len()} {xs.zip(xs).len()}\")\n    let nothing: Opt[Int] = [].min()\n    print(\"{nothing.is_none()} {xs.len()}\")\n}\n";
const HELPERS_OUT: &str = "10 1 3 3,1,2 1,3,2,1,3\n1,1,2,3,3 2 71 3 1\noll\u{e9}h 1010 ff -101 0 2 5 5\ntrue 5\n";

#[test]
fn list_str_and_int_helpers() {
    assert_eq!(interp(HELPERS).unwrap(), HELPERS_OUT);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn list_str_and_int_helpers_natively() {
    let out = native(HELPERS);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(stdout(&out), HELPERS_OUT);
}

const RANGES: &str = "fn main() {\n    print(\"{(1..=5).sum()} {(1..4).map(|x| x * x).join(\",\")} {(1..=10).filter(|x| x % 3 == 0).join(\",\")}\")\n    print(\"{(1..=5).fold(1, |a, b| a * b)} {(2..7).all(|d| 7 % d != 0)} {(1..9).count(|x| x % 2 == 0)} {(5..2).len()} {(3..=3).len()}\")\n    let n = 4\n    print(\"{(0..n).reversed().join(\" \")} {math.pow(2, 10)}\")\n}\n";
const RANGES_OUT: &str = "15 1,4,9 3,6,9\n120 true 4 0 1\n3 2 1 0 1024\n";

#[test]
fn ranges_are_lists_of_their_values() {
    assert_eq!(interp(RANGES).unwrap(), RANGES_OUT);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn ranges_are_lists_natively() {
    let out = native(RANGES);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(stdout(&out), RANGES_OUT);
}

#[test]
fn building_a_long_list_takes_linear_time() {
    // Appending hands the list over instead of copying it: 200 000 pushes, and a
    // range of 100 000 values, finish at once (copying each time took minutes).
    let src = "fn main() {\n    var out: List[Int] = []\n    var i = 0\n    while i < 200000 {\n        out.push(i)\n        i += 1\n    }\n    print(\"{out.len()} {(1..=100000).sum()}\")\n}\n";
    let start = std::time::Instant::now();
    let out = interp(src).unwrap();
    assert_eq!(out, "200000 5000050000\n");
    assert!(start.elapsed().as_secs() < 30, "{:?}", start.elapsed());
}

#[test]
fn a_loop_body_may_end_in_any_value() {
    // `insert` returns the replaced value; as the last line of a loop it is dropped.
    let src = "fn main() {\n    var m: Map[Str, Str] = Map.new()\n    for a in args() {\n        m.insert(a, \"v{a}\")\n    }\n    var n = 0\n    while n < 3 {\n        m.insert(\"k\", \"x{n}\")\n        n += 1\n    }\n    print(\"{m.len()} {m.get(\"k\").unwrap_or(\"-\")}\")\n}\n";
    assert_eq!(interp_args(src, vec!["a".into(), "a".into(), "b".into()]).unwrap(), "3 x2\n");
}

#[test]
fn statements_at_the_top_of_a_file_are_main() {
    let src = "fn double(n: Int) -> Int {\n    n * 2\n}\n\nvar total = 0\nfor a in args() {\n    total += double(a.int_or(0))\n}\nprint(total)\n";
    assert_eq!(interp_args(src, vec!["1".into(), "2".into(), "3".into()]).unwrap(), "12\n");
    #[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
    assert_eq!(stdout(&native_args(src, &["4", "5"])), "18\n");
}

#[test]
fn a_script_and_fn_main_cannot_be_mixed() {
    let found = codes("print(1)\n\nfn main() {\n}\n");
    assert!(found.iter().any(|c| c == "E0102"), "{found:?}");
}

const COMPTIME: &str = "fn fib(n: Int) -> Int {\n    if n < 2 { n } else { fib(n - 1) + fib(n - 2) }\n}\nconst FIB_20 = comptime fib(20)\nprint(FIB_20)\nprint(comptime \"ab\".repeat(3))\nprint(comptime 2.5 * 4.0)\nprint(comptime fib(10) > 50)\n";

#[test]
fn comptime_values_are_computed_by_the_compiler() {
    assert_eq!(interp(COMPTIME).unwrap(), "6765\nababab\n10.0\ntrue\n");
    // The program holds the constants: `fib` is never called from `main` (`siq sir` prints the program).
    let dir = common::program("t.sq", COMPTIME);
    let o = common::siq_in(&dir, &["sir", "t.sq"]);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let main = o.stdout.split("\nfn ").find(|f| f.starts_with("main")).unwrap_or_else(|| panic!("no main in\n{}", o.stdout));
    assert!(main.contains("ababab") && !main.contains("call fib"), "{main}");
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn comptime_values_run_natively() {
    assert_eq!(stdout(&native(COMPTIME)), "6765\nababab\n10.0\ntrue\n");
}

/// The codes `siq build` reports (`comptime` runs only when building). The fuel of `comptime` evaluation is the
/// compiler's own (100 000 000 steps); the argument says what the program needs at most.
fn build_codes(src: &str, _fuel: u64) -> Vec<String> {
    common::build_codes(src)
}

#[test]
fn comptime_mistakes_are_reported() {
    // Locals of the surrounding function are not available.
    assert_eq!(build_codes("fn main() {\n    let n = 3\n    print(comptime n + 1)\n}\n", 1000), vec!["E0442"]);
    // Effects are not allowed, directly or through a call.
    assert_eq!(build_codes("fn main() {\n    print(comptime io.print(\"x\"))\n}\n", 1000), vec!["E0443"]);
    assert_eq!(build_codes("fn say() !io {\n    print(\"x\")\n}\nfn main() {\n    print(comptime say())\n}\n", 1000), vec!["E0443"]);
    // Only scalar values can be put into the program.
    assert_eq!(build_codes("print(comptime [1, 2])\n", 1000), vec!["E0444"]);
    // A budget stops runaway code, and a panic is an error at compile time.
    assert_eq!(build_codes("fn spin() -> Int {\n    loop {\n    }\n}\nprint(comptime spin())\n", 10_000), vec!["E0444"]);
    assert_eq!(build_codes("fn boom() -> Int {\n    panic(\"no\")\n}\nprint(comptime boom())\n", 1000), vec!["E0444"]);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_allocator_serves_small_and_large_blocks() {
    // Small blocks from the size classes, large lists from their own mappings (growing by
    // doubling frees the old ones), everything released at exit (leak check is on).
    let src = "var xs: List[Int] = []\nfor i in 0..300000 {\n    xs.push(i)\n}\nvar words: List[Str] = []\nfor i in 0..20000 {\n    words.push(\"w{i % 97}\")\n}\nprint(\"{xs.sum()} {words.counts().len()} {xs.len()}\")\n";
    let out = native(src);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(stdout(&out), "44999850000 97 300000\n");
}

const FIELD_UPDATES: &str = "struct Bag{\nitems:List[Int]\nnames:List[Str]\n}\nimpl Bag{\nfn add(mut self,x:Int){\nself.items.push(x)\nself.names.push(\"n{x}\")\n}\nfn total(self)->Int{\nself.items.sum()\n}\n}\nvar a=Bag{items:[1,2],names:[]}\nvar b=a\nb.add(10)\nb.add(20)\nvar c=b\nc.add(30)\nprint(\"{a.items.len()} {b.items.len()} {c.items.len()} {a.total()} {b.total()} {c.total()} {c.names.join(\",\")}\")\nvar m:Map[Str,Int]=Map.new()\nfor i in 0..50{\nm.insert(\"k{i%7}\",i)\n}\nlet snapshot=m\nm.insert(\"k0\",1000)\nprint(\"{m.len()} {m.get(\"k0\").unwrap_or(0)} {snapshot.get(\"k0\").unwrap_or(0)}\")\n";
const FIELD_UPDATES_OUT: &str = "2 4 5 3 33 63 n10,n20,n30\n7 1000 49\n";
/// Many updates through a field: linear when the struct is unique.
const FIELD_PUSHES: &str = "struct Bag{\nitems:List[Int]\n}\nimpl Bag{\nfn add(mut self,x:Int){\nself.items.push(x)\n}\n}\nvar big=Bag{items:[]}\nfor i in 0..200000{\nbig.add(i)\n}\nprint(big.items.len())\n";

#[test]
fn field_updates_keep_value_semantics() {
    assert_eq!(interp(FIELD_UPDATES).unwrap(), FIELD_UPDATES_OUT);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn field_updates_are_in_place_when_unique_and_copied_when_shared() {
    let out = native(FIELD_UPDATES);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(stdout(&out), FIELD_UPDATES_OUT);
    // 200 000 pushes through a field copied the list each time (minutes).
    let out = native(FIELD_PUSHES);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(stdout(&out), "200000
");
    // Not a wall-clock limit (it failed on a loaded machine): the allocations of 2,000 pushes through a field are counted. In place they are the doublings of
    // the list (about a dozen); a copy of the list at each push would be 2,000 and more.
    let bench = "use std.bench\nstruct Bag{\nitems:List[Int]\n}\nimpl Bag{\nfn add(mut self,x:Int){\nself.items.push(x)\n}\n}\nbench \"pushes\" {\nvar big=Bag{items:[]}\nfor i in 0..2000{\nbig.add(i)\n}\nlet _b=bench.black_box(big.items.len())\n}\n";
    let dir = common::program("field_pushes_bench.sq", bench);
    let o = common::siq_in(&dir, &["bench", "field_pushes_bench.sq", "--json", "--millis", "100"]);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    let at = o.stdout.find("\"allocs_per_op\":").unwrap_or_else(|| panic!("{}", o.stdout)) + "\"allocs_per_op\":".len();
    let allocs: f64 = o.stdout[at..].split(',').next().unwrap().trim().parse().unwrap();
    assert!(allocs < 100.0, "{allocs} allocations for 2,000 pushes through a field (a copy each time is 2,000)");
}

#[cfg(all(windows, target_arch = "x86_64"))]
#[test]
fn crashes_end_with_an_error_message_and_exit_code_101() {
    // Runaway recursion and a wild pointer are traps like any other.
    let out = native("fn f(n:Int)->Int{\nf(n+1)+1\n}\nprint(f(0))\n");
    assert_eq!(out.status.code(), Some(101));
    assert!(String::from_utf8_lossy(&out.stderr).contains("stack overflow"), "{}", String::from_utf8_lossy(&out.stderr));
    let out = native("let p:Ptr[Int]=Ptr.null()\nprint(unsafe{p.read()})\n");
    assert_eq!(out.status.code(), Some(101));
    assert!(String::from_utf8_lossy(&out.stderr).contains("invalid memory access"));
    // Ordinary traps still say what happened.
    let out = native("let xs=[1,2,3]\nprint(xs[args().len()+5])\n");
    assert_eq!(out.status.code(), Some(101));
    assert!(String::from_utf8_lossy(&out.stderr).contains("index 5 out of bounds for length 3"));
}

#[cfg(all(windows, target_arch = "x86_64"))]
#[test]
fn memory_use_is_capped() {
    // 800 million words would be 6.4 GB; the cap is 4 GiB.
    let out = native("let xs:List[Int]=List.with_capacity(800000000)\nprint(xs.len())\n");
    assert_eq!(out.status.code(), Some(101));
    assert!(String::from_utf8_lossy(&out.stderr).contains("out of memory"), "{}", String::from_utf8_lossy(&out.stderr));
    // Blocks freed give their share back: repeated large allocations stay within the cap.
    let out = native("var n=0\nfor i in 0..40{\nlet xs:List[Int]=List.with_capacity(30000000)\nn+=xs.len()\n}\nprint(n)\n");
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(stdout(&out), "0\n");
}

const STRUCTURAL_EQ: &str = "@derive(Eq)
enum Shape {\n    Dot\n    Circle(Float)\n    Rect { w: Int, h: Int }\n}\n@derive(Eq)\nenum Tree {\n    Leaf(Int)\n    Node(Tree, Tree)\n}\n@derive(Eq)\nstruct P {\n    x: Int\n    name: Str\n    tags: List[Int]\n}\nlet a: Opt[Str] = some(\"x\")\nlet b: Opt[Str] = some(\"x\")\nlet c: Opt[Str] = none\nprint(\"{a == b} {a == c} {c == c} {a != c}\")\nprint(\"{(1, \"a\") == (1, \"a\")} {(1, \"a\") == (2, \"a\")} {(1, (2, \"z\")) == (1, (2, \"z\"))}\")\nprint(\"{Shape.Dot == Shape.Dot} {Shape.Circle(1.5) == Shape.Circle(1.5)} {Shape.Circle(1.5) == Shape.Dot} {Shape.Rect { w: 1, h: 2 } == Shape.Rect { w: 1, h: 2 }} {Shape.Rect { w: 1, h: 2 } == Shape.Rect { w: 1, h: 3 }}\")\nlet t1 = Tree.Node(Tree.Leaf(1), Tree.Node(Tree.Leaf(2), Tree.Leaf(3)))\nlet t2 = Tree.Node(Tree.Leaf(1), Tree.Node(Tree.Leaf(2), Tree.Leaf(3)))\nlet t3 = Tree.Node(Tree.Leaf(1), Tree.Node(Tree.Leaf(2), Tree.Leaf(4)))\nprint(\"{t1 == t2} {t1 == t3}\")\nlet r: Res[Int, Str] = ok(1)\nlet s: Res[Int, Str] = err(\"e\")\nprint(\"{r == r} {r == s} {s == s}\")\nlet p = P { x: 1, name: \"n\", tags: [1, 2] }\nprint(\"{p == P { x: 1, name: \"n\", tags: [1, 2] }} {p == P { x: 1, name: \"n\", tags: [1] }}\")\n";
const STRUCTURAL_EQ_OUT: &str = "true false true true\ntrue false true\ntrue true false true false\ntrue false\ntrue false true\ntrue false\n";

#[test]
fn equality_is_structural() {
    assert_eq!(interp(STRUCTURAL_EQ).unwrap(), STRUCTURAL_EQ_OUT);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn equality_is_structural_natively() {
    let out = native(STRUCTURAL_EQ);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(stdout(&out), STRUCTURAL_EQ_OUT);
}

#[test]
fn unknown_methods_of_library_types_are_errors() {
    for body in ["\"a\".nonsense()", "\"x\".to_string()", "(-3).sqr()", "[1].zigzag(2)", "some(1).unwrap_of(0)", "2.5.floorr()", "true.flip()", "'a'.shout()"] {
        let src = format!("fn main() {{\n    print({body})\n}}\n");
        assert_eq!(codes(&src), vec!["E0425"], "{body}");
    }
    // A near miss gets a spelling suggestion.
    let d = common::check_json("fn main() {\n    print(\"a\".uper())\n}\n");
    assert_eq!(common::first_fix(&d[0]), "upper");
}

const TRANCHE: &str = r#"fn main() {
    print("{arg(0).int() + arg(1).int()} [{arg(7)}] {args().ints().sum()} {args().ints().join(",")} {"x".int()}")
    print("{min(3, 2)} {max("a", "b")} {min(2.5, 1.5)} {abs(-4)} {gcd(-12, 18)} {pow(2, 10)}")
    print("{(-3).abs()} {3.min(4)} {3.max(4)} {2.pow(5)} {12.gcd(-18)} {0.abs()}")
    let xs = [1, 2, 3, 4]
    print("{xs.windows(2).map(|w| w.sum()).join(",")} {xs.windows(4).len()} {xs.windows(5).len()} {xs.windows(0).len()}")
    let nothing: List[Int] = []
    let rs = "aabccc".chars().runs()
    print("{rs.len()} {rs.map(|r| "{r.0}{r.1}").concat()} {nothing.runs().len()}")
    print("{(1..=5).prod()} {(1..1).prod()} {xs.take(2).join(",")} {xs.take(9).len()} {xs.take(-1).len()} {xs.drop(3).join(",")} {xs.drop(9).len()} {xs.drop(-2).len()}")
    print("{xs.flat_map(|x| [x, x * 10]).join(",")} {[1, 2].flat_map(|_x| "ab".chars()).len()}")
    let words = ["bb", "a", "ccc", "dd", "e"]
    print("{words.max_by(|w| w.len()).unwrap()} {words.min_by(|w| w.len()).unwrap()} {words.sort_by(|w| w.len()).join(",")} {words.sort_by(|w| 0 - w.len()).join(",")}")
    let none_by: Opt[Int] = [].max_by(|x| x)
    print("{none_by.is_none()} {words.sort_by(|w| w).join("")} {nothing.sort_by(|x| x).len()}")
    print("{'A'.is_upper()} {'a'.is_upper()} {'a'.is_lower()} {'1'.is_lower()} {'q'.upper()}{'Q'.lower()}{'-'.upper()} {'7'.digit()} {'x'.digit()}")
    print("{4096.digits().join(",")} {(-905).digits().join(",")} {0.digits().len()} {255.radix(16)} {10.bin()} {255.hex()} {(-5).radix(2)}")
    print("{["a", "b", "c"].concat()} {["1", "2", "x"].ints().join(",")} {[].concat().len()}")
}
"#;
const TRANCHE_OUT: &str = "19 [] 19 12,7 0
2 b 1.5 4 6 1024
3 3 4 32 6 0
3,5,7 1 0 0
3 a2b1c3 0
120 1 1,2 4 0 4 0 4
1,10,2,20,3,30,4,40 4
ccc a a,e,bb,dd,ccc ccc,bb,dd,a,e
true abbcccdde 0
true false true false Qq- 7 -1
4,0,9,6 9,0,5 1 ff 1010 ff -101
abc 1,2,0 0
";

#[test]
fn library_tranche_for_short_programs() {
    let out = interp_args(TRANCHE, vec!["12".into(), "7".into()]).unwrap();
    assert_eq!(out, TRANCHE_OUT);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn library_tranche_for_short_programs_natively() {
    let out = native_args(TRANCHE, &["12", "7"]);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(stdout(&out), TRANCHE_OUT);
}

#[test]
fn prelude_functions_join_only_when_called() {
    // A program's own `min` replaces the prelude's; a method named `max` does not.
    let src = "fn min(a: Int, b: Int) -> Int {
    a * 100 + b
}

struct P {
    v: Int
}

impl P {
    fn max(self, o: Int) -> Int {
        self.v + o
    }
}

fn main() {
    print(\"{min(1, 2)} {max(1, 2)} {P { v: 5 }.max(1)}\")
}
";
    assert_eq!(interp(src).unwrap(), "102 2 6
");
    // Neither the prelude nor `std.io` is linked for a program that calls nothing from them.
    assert!(codes("fn main() {
    let min = 3
    let _x = min
}
").is_empty());
}

const OPERATORS: &str = r##"fn main() {
    var s = "ab"
    s += "cd"
    print(s + "!" + "?")
    print("{2 ** 10} {-2 ** 2} {2 ** 3 ** 2} {2 ** 0} {(-2) ** 3}")
    print("{2.0 ** -2} {1.5 ** 3} {10 - 2 ** 2 * 3}")
    let xs = [1, 2] + [3]
    var ys = [0] * 3
    ys += [7]
    let zs = 2 * [1, 2]
    print("{xs.sum()} {ys.len()} {ys.sum()} {zs.join(",")} {(xs * 0).len()}")
    var q = "q"
    q *= 3
    print("{"ab" * 3} {3 * "x"} {q} {("z" * 0).len()}")
    var grid = [[0] * 3] * 2
    grid[0][1] = 5
    print("{grid[0].sum()} {grid[1].sum()} {grid.len()}")
    let n = 5
    let words = ["a"] + ["b", "c"]
    print("{n ** 2 + n * [1].len()} {words.join("")} {n * 2 + 1}")
}
"##;
const OPERATORS_OUT: &str = "abcd!?\n1024 -4 512 1 -8\n0.25 3.375 -2\n6 4 7 1,2,1,2 0\nababab xxx qqq 0\n5 0 2\n30 abc 11\n";

#[test]
fn python_operators_on_strings_lists_and_powers() {
    assert_eq!(interp(OPERATORS).unwrap(), OPERATORS_OUT);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn python_operators_natively() {
    let out = native(OPERATORS);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(stdout(&out), OPERATORS_OUT);
}

#[test]
fn power_traps_and_misuse_of_the_new_operators() {
    let run = |body: &str| interp(Box::leak(format!("fn main() {{\n    let n = 63\n    let m = -1\n    print({body})\n}}\n").into_boxed_str()));
    assert!(run("2 ** n").unwrap_err().contains("overflow"));
    assert!(run("2 ** m").unwrap_err().contains("requires"));
    assert_eq!(run("0 ** 0").unwrap(), "1\n");
    assert_eq!(run("(-2) ** 63").unwrap(), "-9223372036854775808\n");
    // Misuse is reported with a teaching message.
    assert_eq!(codes("fn f(a: Str, b: Int) -> Str {\n    a + b\n}\n"), vec!["E0401"]);
    assert_eq!(codes("fn f(a: Str) -> Str {\n    a - a\n}\n"), vec!["E0401"]);
    // A `Float` power takes an `Int` or a `Float` exponent (`powi`, `powf`), nothing else.
    assert!(codes("fn f(a: Float, b: Float) -> Float {\n    a ** b\n}\n").is_empty());
    assert_eq!(codes("fn f(a: Float, b: Str) -> Float {\n    a ** b\n}\n"), vec!["E0400"]);
    assert_eq!(codes("fn f(a: I32) -> I32 {\n    a ** 2\n}\n"), vec!["E0401"]);
    assert_eq!(codes("fn f(a: List[Int], b: List[Str]) -> List[Int] {\n    a + b\n}\n"), vec!["E0400"]);
    assert_eq!(codes("fn f(a: List[Int], b: List[Int]) -> List[Int] {\n    a * b\n}\n"), vec!["E0400"]);
    assert_eq!(codes("fn f(a: Str) -> Str {\n    a * 1.5\n}\n"), vec!["E0400"]);
    assert!(codes("fn f(a: Str, n: Int) -> Str {\n    var t = a + \"x\"\n    t += a\n    t *= n\n    t + a * n\n}\n").is_empty());
}

const DESTRUCTURING: &str = r##"struct P {
    x: Int
    y: Int
}

fn main() {
    var a = 0
    var b = 1
    for _i in 0..10 {
        (a, b) = (b, a + b)
    }
    print("{a} {b}")
    var xs = [1, 2, 3]
    (xs[0], xs[2]) = (xs[2], xs[0])
    print(xs.join(","))
    var p = P { x: 1, y: 2 }
    (p.x, p.y) = (p.y, p.x)
    print("{p.x} {p.y}")
    var s = "a"
    var t = "b"
    (s, t) = (t, s)
    print(s + t)
    var c = 0
    var d = 0
    var e = 0
    (c, (d, e)) = (1, (2, 3))
    print("{c}{d}{e}")
    let pairs = [(1, "a"), (2, "bb")]
    let total = pairs.map(|(n, w2)| n + w2.len()).sum()
    print(total)
    let both = [(1, 2), (3, 4)].fold(0, |acc, (u, v)| acc + u * v)
    print(both)
    let nested = [((1, 2), 3)].map(|((a1, b1), c1)| a1 + b1 + c1)
    print(nested.sum())
    for (i, w) in ["x", "y"].enumerate() {
        print("{i}{w}")
    }
    let by_len = ["bb", "a", "ccc"].enumerate().max_by(|(_, w3)| w3.len())
    print(by_len.unwrap().0)
}
"##;
const DESTRUCTURING_OUT: &str = "55 89\n3,2,1\n2 1\nba\n123\n6\n14\n6\n0x\n1y\n2\n";

#[test]
fn closure_parameters_and_assignments_destructure() {
    assert_eq!(interp(DESTRUCTURING).unwrap(), DESTRUCTURING_OUT);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn destructuring_natively() {
    let out = native(DESTRUCTURING);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(stdout(&out), DESTRUCTURING_OUT);
}

#[test]
fn destructuring_mistakes_are_reported() {
    // Targets must be places, assignable, and the shapes must agree.
    assert_eq!(codes("fn f() {\n    var a = 0\n    (a, 1) = (1, 2)\n}\n"), vec!["E0408"]);
    assert_eq!(codes("fn f(a: Int) {\n    var b = 0\n    (a, b) = (1, 2)\n    print(b)\n}\n"), vec!["E0408"]);
    assert_eq!(codes("fn f() {\n    var a = 0\n    var b = 0\n    (a, b) = (1, 2, 3)\n}\n"), vec!["E0400"]);
    assert_eq!(codes("fn f() {\n    var a = 0\n    var b = 0\n    (a, b) = 5\n}\n"), vec!["E0400"]);
    assert_eq!(codes("fn f() {\n    var a = 0\n    var b = 0\n    (a, b) += (1, 2)\n}\n"), vec!["E0401"]);
    assert_eq!(codes("fn f(xs: List[(Int, Int)]) -> Int {\n    xs.map(|(a, b)| a + b).sum()\n}\n"), Vec::<&str>::new());
    assert_eq!(codes("fn f(xs: List[(Int, Int)]) -> Int {\n    xs.map(|(a, b, c)| a + b).sum()\n}\n"), vec!["E0400", "W0001"]);
    assert_eq!(codes("fn f(xs: List[Opt[Int]]) -> Int {\n    xs.map(|(a, b)| a).len()\n}\n"), vec!["E0400", "W0001"]);
}

const HOLES: &str = r##"fn add(a: Int, b: Int) -> Int {
    a + b
}

fn main() {
    let xs = [3, 1, 4, 1, 5]
    print(xs.map(_ * 2).join(","))
    print(xs.filter(_ > 3).join(","))
    print(xs.fold(0, _ + _))
    print(["bb", "a", "ccc"].sort_by(_.len()).join(" "))
    print(xs.map(add(_, 10)).join(","))
    let inc = add(_, 1)
    print(inc(41))
    print(xs.map((_, 1)).len())
    print(xs.map(_ * 2 + 1).sum())
    print(["x", "yy"].map("{_}!").join(""))
    print(xs.any(_ == 4))
    print(xs.map(|x| xs.map(_ + x).sum()).join(","))
    print([[1, 2], [3]].map(_.len()).join(","))
    let pairs = xs.zip(xs).map(|(a, b)| a * b).sum()
    let ignored = [1, 2].map(|_| 0).sum()
    var count = 0
    for _ in 0..3 {
        count += 1
    }
    let _ = pairs
    print("{pairs} {ignored} {count}")
}
"##;
const HOLES_OUT: &str = "6,2,8,2,10\n4,5\n14\na bb ccc\n13,11,14,11,15\n42\n5\n33\nx!yy!\ntrue\n29,19,34,19,39\n2,1\n52 0 3\n";

#[test]
fn underscore_in_a_call_argument_is_a_closure() {
    assert_eq!(interp(HOLES).unwrap(), HOLES_OUT);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn underscore_closures_natively() {
    let out = native(HOLES);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(stdout(&out), HOLES_OUT);
}

#[test]
fn underscore_outside_a_call_argument_is_an_error() {
    assert_eq!(codes("fn f() -> Int {\n    let x = _ + 1\n    x\n}\n"), vec!["E0113"]);
    assert_eq!(codes("fn f(xs: List[Int]) -> Int {\n    xs.map(|x| _ + x).len()\n}\n"), vec!["E0113"]);
    assert_eq!(codes("fn f() -> List[Int] {\n    [_, 1]\n}\n"), vec!["E0113"]);
    // The wildcard of patterns and closure parameters is unchanged.
    assert!(codes("fn f(xs: List[Int]) -> Int {\n    let _ = 1\n    match xs.len() {\n        0 => 1\n        _ => 2\n    }\n}\n").is_empty());
}

#[test]
fn underscore_closures_are_typed_like_written_ones() {
    // The parameter takes its type from the context, and a wrong use is an ordinary type error.
    assert_eq!(codes("fn f(xs: List[Int]) -> List[Int] {\n    xs.map(_ + 1)\n}\n"), Vec::<&str>::new());
    assert_eq!(codes("fn f(xs: List[Int]) -> List[Int] {\n    xs.map(_ + \"a\")\n}\n"), vec!["E0400"]);
    assert_eq!(codes("fn f(xs: List[Str]) -> List[Int] {\n    xs.map(_.len())\n}\n"), Vec::<&str>::new());
}

const MAP_INDEX: &str = "fn main() {
    var m: Map[Str, Int] = Map.new()
    m[\"a\"] = 1
    m[\"b\"] += 5
    m[\"b\"] += 5
    m[\"a\"] = m[\"a\"] * 10 + m[\"b\"]
    var w: Map[Int, Str] = Map.new()
    w[2] += \"ab\"
    w[2] += \"cd\"
    w[1] = \"z\"
    var g: Map[Int, List[Int]] = Map.new()
    g[1] += [2]
    g[1] += [3]
    g[2] = [9]
    g[2][0] = 7
    let snap = g
    g[1] += [4]
    var f: Map[Str, Int] = Map.new()
    f[\"p\"] -= 3
    print(\"{m[\"a\"]} {m[\"b\"]} {m.len()} {w[1]}{w[2]} {g[1].len()} {g[2][0]} {snap[1].len()} {f[\"p\"]}\")
}
";

/// `m[k]`, `m[k] = v` and `m[k] += d` agree between the interpreter and native code, without leaks.
#[test]
fn map_indexing() {
    // Float values (the native `List[Float]` push is not reliable yet, so interpreter only).
    assert_eq!(interp("fn main() {
    var f: Map[Str, Float] = Map.new()
    f[\"p\"] -= 1.5
    f[\"p\"] *= 2.0
    print(f[\"p\"])
}
").unwrap(), "-3.0
");
    assert_eq!(interp(MAP_INDEX).unwrap(), "20 10 2 zabcd 3 7 2 -3\n");
    #[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
    {
        let out = native(MAP_INDEX);
        assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stderr));
        assert_eq!(stdout(&out), "20 10 2 zabcd 3 7 2 -3\n");
    }
}

#[test]
fn a_missing_map_key_traps() {
    let src = "fn main() {\n    var m: Map[Str, Int] = Map.new()\n    m[\"a\"] = 1\n    print(m[\"b\"])\n}\n";
    let err = interp(src).unwrap_err();
    assert!(err.contains("key not found in map"), "{err}");
    #[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
    {
        let out = native(src);
        assert_eq!(out.status.code(), Some(101));
        assert!(String::from_utf8_lossy(&out.stderr).contains("key not found in map"), "{}", String::from_utf8_lossy(&out.stderr));
    }
}

#[test]
fn map_index_misuse() {
    // The maps here are local and not read again, so W0024 comes with the error.
    // A value type that is not a number, `Str` or list cannot be updated in place.
    assert_eq!(codes("struct P { x: Int }\nfn f(m: Map[Int, P]) {\n    var n = m\n    n[1] += P { x: 1 }\n}\n"), vec!["E0401", "W0024"]);
    assert_eq!(codes("fn f() {\n    var m: Map[Int, Int] = Map.new()\n    m[\"a\"] = 1\n}\n"), vec!["W0024", "E0400"]);
    assert_eq!(codes("fn f() {\n    var m: Map[Int, Int] = Map.new()\n    m[1] = \"a\"\n}\n"), vec!["W0024", "E0400"]);
    assert_eq!(codes("fn f(m: Map[Int, Int]) {\n    m[1] = 2\n}\n"), vec!["E0408"]);
    assert_eq!(codes("fn f() {\n    var m: Map[Int, Opt[Int]] = Map.new()\n    m[1] += some(1)\n}\n"), vec!["E0401", "W0024"]);
}

#[test]
fn network_effects_are_checked() {
    assert_eq!(codes("use std.net\npub fn f() -> Bool {\n    net.connect(\"localhost\", 80).is_ok()\n}\n"), vec!["E0440"]);
    // `std.http` brings `std.net` and `std.url` along; the pure modules need no effects.
    assert!(codes("use std.http\nuse std.net\npub fn f() -> Int !net {\n    match http.get(\"http://localhost/\") {\n        ok(r) => r.status\n        err(http.Err.Net(net.Err.Refused)) => -1\n        err(_) => 0\n    }\n}\n").is_empty());
    assert!(codes("use std.regex\nuse std.base64\nuse std.date\npub fn f() -> Bool {\n    regex.compile(\"a+\").is_ok() and base64.encode(\"x\") == \"eA==\" and date.from_unix(0).year == 1970\n}\n").is_empty());
}

#[test]
fn libraries_on_the_interpreter() {
    let out = interp("use std.hash\nuse std.csv\nuse std.log\npub fn main() !io !panic {\n    print(hash.sha256(\"abc\"))\n    print(csv.write(csv.parse(\"a,\\\"b,c\\\"\").unwrap()))\n    log.debug(\"hidden unless LOG=debug\")\n}\n").unwrap();
    assert_eq!(out, "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad\na,\"b,c\"\n\n");
}

/// The `test` blocks inside library modules (`siq test std.net`) pass, can reach the module's private
/// items, and join no other program.
#[test]
fn tests_inside_library_modules() {
    let dir = common::scratch("std-tests");
    let mut ran = 0;
    for name in modules() {
        if name == "core" || name == "prelude" || name == "prelude_traits" {
            continue;
        }
        let o = common::siq_in(&dir, &["test", "--json", &format!("std.{name}")]);
        let v = common::json::parse(o.stdout.trim()).unwrap_or_else(|| panic!("std.{name}: {}{}", o.stdout, o.stderr));
        for t in v.get("tests").and_then(|t| t.as_array()).unwrap() {
            assert!(matches!(t.get("ok"), Some(common::json::Value::Bool(true))), "std.{name}: {}", t.to_json());
            ran += 1;
        }
    }
    assert!(ran >= 5, "{ran} tests");
    assert_eq!(common::tests("use std.net\nuse std.regex\ntest \"mine\" {\n    assert 1 + 1 == 2\n}\n").len(), 1);
    let _ = std::fs::remove_dir_all(&dir);
}

/// 6.1q: `Str.lines()` splits at line feeds, drops one `\r` before each, and has no empty piece after the last feed; a
/// lone `\r` (not before a feed) stays, `split("\n")` keeps both.
#[test]
fn str_lines_drops_carriage_returns_and_the_last_empty_piece() {
    let out = interp(
        "fn show(xs: List[Str]) -> Str {\n    \"{xs.len()}:{xs.map(|x| x.len().show()).join(\",\")}\"\n}\nfn main() {\n    print(show(\"a\\nb\\n\".lines()))\n    print(show(\"a\\r\\nb\\r\\n\".lines()))\n    print(show(\"\".lines()))\n    print(show(\"\\n\".lines()))\n    print(show(\"\\r\\n\".lines()))\n    print(show(\"a\\n\\nb\".lines()))\n    print(show(\"a\\r\\r\\nb\".lines()))\n    print(show(\"x\\ry\".lines()))\n    print(show(\"é\\r\\nü\".lines()))\n    print(show(\"a\\n\".split(\"\\n\")))\n}\n",
    )
    .unwrap();
    assert_eq!(out.replace("\r\n", "\n"), "2:1,1\n2:1,1\n0:\n1:0\n1:0\n3:1,0,1\n2:2,1\n1:3\n2:1,1\n2:1,0\n");
}

/// Runs a freshly written executable. On Linux another test forking at the moment the file
/// was written can hold it open for writing, so the start retries on "Text file busy".
#[allow(dead_code)]
fn spawn_output(cmd: &mut std::process::Command) -> std::process::Output {
    let mut tries = 0;
    loop {
        match cmd.output() {
            Err(e) if e.kind() == std::io::ErrorKind::ExecutableFileBusy && tries < 50 => {
                tries += 1;
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            r => break r.unwrap(),
        }
    }
}

/// `repeat`, `upper`, `lower`, `swapcase` and `replace` work in blocks (7.28): the counts and the matches that cross a block, and the
/// characters of more than one byte, give what a loop of single steps gives.
#[test]
fn text_operations_in_blocks_agree_with_a_loop_of_single_steps() {
    let src = r#"fn naive(s: Str, n: Int) -> Str {
    var parts: List[Str] = []
    for _i in 0..n {
        parts.push(s)
    }
    parts.join("")
}

fn shifted(s: Str, mode: Int) -> Str {
    var parts: List[Str] = []
    for c in s.chars() {
        let k = c.code()
        let up = k >= 97 and k <= 122
        let low = k >= 65 and k <= 90
        if mode == 0 and up {
            parts.push(c.upper().to_str())
        } else if mode == 1 and low {
            parts.push(c.lower().to_str())
        } else if mode == 2 and up {
            parts.push(c.upper().to_str())
        } else if mode == 2 and low {
            parts.push(c.lower().to_str())
        } else {
            parts.push(c.to_str())
        }
    }
    parts.join("")
}

fn main() {
    var bad = 0
    for w in ["a", "é", "abc", "日本"] {
        for k in [0, 1, 2, 3, 21845, 21846, 32767, 32768, 32769, 65535, 65536, 65537] {
            if w.repeat(k) != naive(w, k) {
                bad += 1
                print("repeat {w} {k}")
            }
        }
    }
    if "".repeat(5) != "" or "ab".repeat(-3) != "" {
        bad += 1
    }
    let t = "héllo wörld ß Éa日本z Q".repeat(5000)
    if t.upper() != shifted(t, 0) or t.lower() != shifted(t, 1) or t.swapcase() != shifted(t, 2) {
        bad += 1
        print("case")
    }
    let u = "ab,".repeat(30000)
    if u.replace(",", "--") != u.split(",").join("--") or u.replace("b,", "") != u.split("b,").join("") or u.replace("zz", "y") != u {
        bad += 1
        print("replace")
    }
    print("bad {bad}")
}
"#;
    assert_eq!(interp(src).unwrap(), "bad 0\n");
    let exe = common::build_exe("blocks_native", src, &[]).unwrap_or_else(|e| panic!("{e}"));
    let o = common::output_within(&mut std::process::Command::new(&exe)).unwrap();
    assert_eq!(common::text(&o.stdout), "bad 0\n");
}
/// 9.533: `json.pretty` has a fixed layout and `parse(pretty(v, n)) == v` (the blocks of `tests/lib/json_pretty.sq`, run on the interpreter).
#[test]
fn json_pretty_has_a_fixed_layout_and_reads_back() {
    let dir = common::scratch("json-pretty");
    std::fs::copy(common::root().join("compiler/tests/lib/json_pretty.sq"), dir.join("json_pretty.sq")).unwrap();
    let o = common::siq_in(&dir, &["test", "json_pretty.sq"]);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains("3 passed, 0 failed"), "{}", o.stdout);
}

/// 9.536: `csv.parse_lines` gives each record with the line it began on (the blocks of `tests/lib/csv_lines.sq`, run on the interpreter).
#[test]
fn csv_lines_say_where_each_record_began() {
    let dir = common::scratch("csv-lines");
    std::fs::copy(common::root().join("compiler/tests/lib/csv_lines.sq"), dir.join("csv_lines.sq")).unwrap();
    let o = common::siq_in(&dir, &["test", "csv_lines.sq"]);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains("4 passed, 0 failed"), "{}", o.stdout);
}

/// 9.538: `cli.try_parse` tells help from a mistake; a spec that declares `-h` or `--help` lists it once (the blocks of `tests/lib/cli_stop.sq`).
#[test]
fn cli_tells_help_from_a_mistake() {
    let dir = common::scratch("cli-stop");
    std::fs::copy(common::root().join("compiler/tests/lib/cli_stop.sq"), dir.join("cli_stop.sq")).unwrap();
    let o = common::siq_in(&dir, &["test", "cli_stop.sq"]);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains("3 passed, 0 failed"), "{}", o.stdout);
}

/// 9.542: `try_argon2`, `try_argon2_keyed`, `try_x25519` and `try_x25519_base` refuse every parameter out of range with a `ParamError` and agree
/// with the panicking functions on right ones (the blocks of `tests/lib/crypto_try.sq`).
#[test]
fn crypto_parameters_from_outside_give_a_res() {
    let dir = common::scratch("crypto-try");
    std::fs::copy(common::root().join("compiler/tests/lib/crypto_try.sq"), dir.join("crypto_try.sq")).unwrap();
    let o = common::siq_in(&dir, &["test", "crypto_try.sq"]);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains("3 passed, 0 failed"), "{}", o.stdout);
}

/// 9.539: `Dec.sqrt` (every mode), `decimal.pi`, `decimal.e` and `decimal.of_big` against Python's `decimal` and an integer Chudnovsky (`tests/lib/decimal_more.sq`).
#[test]
fn decimal_square_roots_pi_and_e_match_an_independent_computation() {
    let dir = common::scratch("decimal-more");
    std::fs::copy(common::root().join("compiler/tests/lib/decimal_more.sq"), dir.join("decimal_more.sq")).unwrap();
    let o = common::siq_in(&dir, &["test", "decimal_more.sq"]);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains("3 passed, 0 failed"), "{}", o.stdout);
}

/// 9.540: `std.semver` against the rules of semver.org and the requirement corpus of `tests/lib/semver_cases.sq` (test, prop and fuzz blocks; the fuzz block
/// runs on its empty input here, `siq fuzz` runs it).
#[test]
fn semver_follows_the_specification() {
    let dir = common::scratch("semver-cases");
    std::fs::copy(common::root().join("compiler/tests/lib/semver_cases.sq"), dir.join("semver_cases.sq")).unwrap();
    let o = common::siq_in(&dir, &["test", "semver_cases.sq"]);
    let f = common::siq_in(&dir, &["fuzz", "semver_cases.sq", "--time", "10", "--no-save"]);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains("0 failed"), "{}", o.stdout);
    assert_eq!(f.status, 0, "{}{}", f.stdout, f.stderr);
    assert!(f.stdout.contains("no crash"), "{}", f.stdout);
}

/// 9.537: `toml.decode[T]` reads a TOML document into a struct with `@derive(Json)` and names the path of a missing or mistyped field (`tests/lib/toml_decode.sq`).
#[test]
fn toml_decodes_into_a_struct_and_names_the_path() {
    let dir = common::scratch("toml-decode");
    std::fs::copy(common::root().join("compiler/tests/lib/toml_decode.sq"), dir.join("toml_decode.sq")).unwrap();
    let o = common::siq_in(&dir, &["test", "toml_decode.sq"]);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains("4 passed, 0 failed"), "{}", o.stdout);
}

/// 9.552: `std.order` (Lamport, hybrid logical clock, version vector): the update rules, the bound, the order of the packed and key forms, the partial order
/// of `compare`, and three replicas with clocks that jump back under `--sim` (`tests/lib/order_cases.sq`; test and prop blocks).
#[test]
fn order_follows_the_rules_of_the_hybrid_clock_and_the_version_vector() {
    let dir = common::scratch("order-cases");
    std::fs::copy(common::root().join("compiler/tests/lib/order_cases.sq"), dir.join("order_cases.sq")).unwrap();
    let o = common::siq_in(&dir, &["test", "order_cases.sq"]);
    let s = common::siq_in(&dir, &["test", "--sim", "--sim-runs", "300", "order_cases.sq"]);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains("0 failed"), "{}", o.stdout);
    assert_eq!(s.status, 0, "{}{}", s.stdout, s.stderr);
}

/// 9.733: `time.Instant` and `time.Duration` compare in the order of time and `Instant.plus` and `minus` undo `since` (`tests/lib/time_instant.sq`: three tests and two
/// `prop` blocks, on the interpreter and, for the tests, natively).
#[test]
fn instants_add_spans_and_compare_in_the_order_of_time() {
    let dir = common::scratch("time-instant");
    std::fs::copy(common::root().join("compiler/tests/lib/time_instant.sq"), dir.join("time_instant.sq")).unwrap();
    let i = common::siq_in(&dir, &["test", "time_instant.sq"]);
    let n = common::siq_in(&dir, &["test", "--native", "time_instant.sq"]);
    let _ = std::fs::remove_dir_all(&dir);
    for o in [&i, &n] {
        assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
        assert!(o.stdout.contains("5 passed, 0 failed"), "{}", o.stdout);
    }
}

/// 9.553: the four state-based types of `std.crdt`: the laws of `join` (idempotent, commutative, associative) over generated histories, each type's own law,
/// `compact`, and the Json and CBOR forms (`tests/lib/crdt_cases.sq`).
#[test]
fn crdt_joins_obey_their_laws() {
    let dir = common::scratch("crdt-cases");
    std::fs::copy(common::root().join("compiler/tests/lib/crdt_cases.sq"), dir.join("crdt_cases.sq")).unwrap();
    let o = common::siq_in(&dir, &["test", "crdt_cases.sq"]);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains("0 failed"), "{}", o.stdout);
}

/// 9.552: `std.order` gives the same lines on a native build as on the interpreter (`tests/lib/order_native.sq`: `pack` and `key` at the top of the range, the
/// update rules, a version vector).
#[test]
fn order_prints_the_same_natively_and_on_the_interpreter() {
    let src = std::fs::read_to_string(common::root().join("compiler/tests/lib/order_native.sq")).unwrap().replace("\r\n", "\n");
    let interp = common::interp(&src).unwrap();
    assert!(interp.contains("9223372036854775807"), "{interp}");
    let exe = common::build_exe("order_native", &src, &[]).unwrap();
    let o = common::run_exe(&exe, &[]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert_eq!(String::from_utf8_lossy(&o.stdout).replace("\r\n", "\n"), interp.replace("\r\n", "\n"));
}

/// 9.553: `std.crdt` gives the same lines on a native build as on the interpreter (`tests/lib/crdt_native.sq`: a join round of each type).
#[test]
fn crdt_prints_the_same_natively_and_on_the_interpreter() {
    let src = std::fs::read_to_string(common::root().join("compiler/tests/lib/crdt_native.sq")).unwrap().replace("\r\n", "\n");
    let interp = common::interp(&src).unwrap();
    assert!(interp.contains("true"), "{interp}");
    let exe = common::build_exe("crdt_native", &src, &[]).unwrap();
    let o = common::run_exe(&exe, &[]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert_eq!(String::from_utf8_lossy(&o.stdout).replace("\r\n", "\n"), interp.replace("\r\n", "\n"));
}

/// The collection methods `Set.of`, `clear`, `retain`, `extend`, `truncate`, the set algebra and `binary_search`, on the interpreter and natively
/// (the blocks of `tests/lib/std_symmetry.sq`); `a.extend(b)` leaves `b` as it was.
#[test]
fn collection_methods_of_lists_maps_and_sets() {
    let dir = common::scratch("std-symmetry");
    std::fs::copy(common::root().join("compiler/tests/lib/std_symmetry.sq"), dir.join("std_symmetry.sq")).unwrap();
    for args in [&["test", "std_symmetry.sq"][..], &["test", "--native", "std_symmetry.sq"]] {
        let o = common::siq_in(&dir, args);
        assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
        assert!(o.stdout.contains("9 passed, 0 failed"), "{}", o.stdout);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The same methods print the same lines on the interpreter, natively and as `wasm` (where `node` is there to run it).
#[test]
fn collection_methods_print_the_same_on_every_target() {
    let src: &'static str = Box::leak(std::fs::read_to_string(common::root().join("compiler/tests/lib/std_symmetry_parity.sq")).unwrap().into_boxed_str());
    let want = "set_of=[1, 2, 3, 4, 5]
set_clear=0,true,5
map_retain=[1, 2, 3, 4]|[(2, \"b\"), (4, \"d\")]|4
map_clear=0,true
list_retain=[4, 2, 6]|[5, 1, 4, 2, 3, 6]
list_extend=[4, 2, 6, 8, 10, 12]|[8, 10, 12]
list_trunc=[4, 2, 6, 8]
list_trunc_noop=[4, 2, 6, 8]
list_trunc_neg=[]
set_alg=[1, 2, 3, 4, 5, 6]|[3, 4]|[1, 2]
bsearch=ok(0),ok(250),err(251),err(500)
big_map_retain=[(0, 0), (100, 100), (200, 200), (300, 300)]
";
    assert_eq!(interp(src).unwrap(), want);
    let exe = common::build_exe("symmetry_native", src, &[]).unwrap_or_else(|e| panic!("{e}"));
    let o = common::output_within(&mut std::process::Command::new(&exe)).unwrap();
    assert_eq!(common::text(&o.stdout), want);
    if std::process::Command::new("node").arg("--version").output().is_ok_and(|o| o.status.success()) {
        let wasm = common::build_exe("symmetry_wasm", src, &["--target", "wasm"]).unwrap_or_else(|e| panic!("{e}"));
        let mut node = std::process::Command::new("node");
        node.arg("--no-warnings").arg(common::root().join("compiler/tests/wasm_node.mjs")).arg(&wasm);
        let o = common::output_within(&mut node).unwrap();
        assert_eq!(common::text(&o.stdout), want);
    }
}
