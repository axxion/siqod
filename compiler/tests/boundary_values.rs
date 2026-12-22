//! 9.643 (F-016, F-017): the size, width and count arguments of the library at the edges of `Int`. A generated program for each function and each value (`Int.min_value()`,
//! -1, 0, 2^31 - 1, 2^62, `Int.max_value()`, and every pair of them for two sizes): what a function that returns a `Res` or a text of any width must never do is trap on
//! arithmetic (`width - self.len()` of `Int.min_value()`, `w * h * 4` of 2^31 - 1 by 2^31 - 1 were two such traps). A size that cannot be made is `out of memory` (9.629); a
//! constructor that multiplies sizes (`png.Image.new`, `plane.Plane.new`, `gfx.Image.new`, `sprite.Frame.new`) keeps the precondition of `siq topic bytes`: a product that does
//! not fit in `Int` is `integer overflow` (or, for the three that share `math.area_len`, the message that names the call and `math.MAX_SAMPLES`), and the table below says so for each; any other end is a new behaviour and fails the test.

mod common;

use std::sync::Mutex;

const MIN: &str = "Int.min_value()";
const MAX: &str = "Int.max_value()";
const VALUES: &[&str] = &[MIN, "-1", "0", "2147483647", "4611686018427387904", MAX];
/// 9.661 (F-004): the counts of the functions that repeat or build a size from a count: values that are no size, the limit of `siq topic bytes` (2^31 - 1 is a real request of 16 GiB for a list, so it is not among them),
/// the limit itself (2^40, where the size is refused), above it, and the end of `Int`.
const COUNTS: &[&str] = &[MIN, "-1", "0", "1099511627776", "4611686018427387904", MAX];

/// 9.661 (F-004 of the third review): what answers a huge count must answer at once (the limit of the test is the time a program may run, so a function that loops over the count fails it by
/// being killed): `out of memory` (sizes of 2^40 or more: lists, numbers of 2^40 bits, scales of 2^40 digits), or the message of its own `requires`, or the value it has for a count that is no size.
const HUGE: &[(&str, &str, &str)] = &[
    ("list_times", "", "let _x = [1, 2] * %A"),
    ("list_times_empty", "", "let e: List[Int] = []\n  let _x = e * %A"),
    ("list_times_str", "", "let _x = [\"ab\"] * %A"),
    ("list_times_method", "", "let _x = [1].times(%A)"),
    ("bigint_shl", "use std.bigint", "let _x = bigint.one().shl(%A)"),
    ("bigint_shl_zero", "use std.bigint", "let _x = bigint.zero().shl(%A)"),
    ("bigint_pow", "use std.bigint", "let _x = bigint.of(3).pow(%A)"),
    ("bigint_pow_two", "use std.bigint", "let _x = bigint.of(2).pow(%A)"),
    ("bigint_pow_one", "use std.bigint", "let _x = bigint.one().pow(%A)"),
    ("bigint_pow_zero", "use std.bigint", "let _x = bigint.zero().pow(%A)"),
    ("bigint_shr", "use std.bigint", "let _x = bigint.one().shr(%A)"),
    ("bigint_bit", "use std.bigint", "let _x = bigint.one().bit(%A)"),
    ("bigint_modpow", "use std.bigint", "let _x = bigint.of(3).modpow(bigint.of(%A), bigint.of(1000))"),
    ("decimal_pi", "use std.decimal", "let _x = decimal.pi(%A)"),
    ("decimal_e", "use std.decimal", "let _x = decimal.e(%A)"),
    ("decimal_from_int", "use std.decimal", "let _x = decimal.from_int(5, %A)"),
    ("decimal_from_parts", "use std.decimal\nuse std.bigint", "let _x = decimal.from_parts(bigint.of(5), %A)"),
    ("decimal_round", "use std.decimal", "let _x = decimal.of(5).round(%A, decimal.Round.Down)"),
    ("decimal_div", "use std.decimal", "let _x = decimal.of(5).div(decimal.of(3), %A, decimal.Round.Down)"),
    ("decimal_sqrt", "use std.decimal", "let _x = decimal.of(5).sqrt(%A, decimal.Round.Down)"),
    ("decimal_pow", "use std.decimal", "let _x = decimal.from_int(5, 2).pow(%A)"),
    ("decimal_pow_unit", "use std.decimal", "let _x = decimal.of(1).pow(%A)"),
    ("decimal_trim_zero", "use std.decimal", "let _x = decimal.from_int(0, 2).trim()"),
    ("decimal_mul_scales", "use std.decimal", "let a = decimal.from_int(5, 1099511627775)\n  let _x = a * a"),
    ("rational_pow", "use std.rational", "let _x = rational.from_int(3).pow(%A)"),
    ("rational_pow_unit", "use std.rational", "let _x = rational.from_int(1).pow(%A)"),
    ("rational_to_decimal", "use std.rational\nuse std.decimal", "let _x = rational.from_int(3).to_decimal(%A, decimal.Round.Down)"),
    ("deque_with_capacity", "use std.deque", "var d: deque.Deque[Int] = deque.Deque.with_capacity(%A)\n  d.push_back(1)"),
    ("heap_with_capacity", "use std.heap", "let _x: heap.Heap[Int] = heap.Heap.with_capacity(%A)"),
    ("bytebuf_put_be", "use std.bytebuf", "var b = bytebuf.new()\n  b.put_be(1, %A)"),
    ("buf_new", "", "let _x: Buf[U8] = Buf.new(%A)"),
    ("bytes_pad", "", "let _x = \"a\".pad_left(%A)"),
];

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    /// Never ends but with status 0 (answers `err`, or a text, or the value) or `out of memory`: no arithmetic trap whatever the argument.
    NoTrap,
    /// Answers with a `Res` (or a value) for every argument: status 0, nothing else.
    Answers,
    /// May end with `integer overflow` (a product of sizes) or `out of memory`, `bad buffer length`, a message of its own precondition, no other trap.
    Precondition,
    /// A count of the library (9.661): the value, `out of memory`, or the message of its own `requires`; no arithmetic trap and no loop over the count.
    Counts,
}

/// (label, use lines, a statement with `A` and `B` for the values, how many values, kind): `%A` and `%B` stand for the values
const PROBES: &[(&str, &str, &str, usize, Kind)] = &[
    ("pad_left", "", "let _x = \"a\".pad_left(%A)", 1, Kind::NoTrap),
    ("pad_right", "", "let _x = \"a\".pad_right(%A)", 1, Kind::NoTrap),
    ("pad_left_with", "", "let _x = \"a\".pad_left_with(%A, 'x')", 1, Kind::NoTrap),
    ("pad_right_with", "", "let _x = \"a\".pad_right_with(%A, 'x')", 1, Kind::NoTrap),
    ("zfill", "", "let _x = \"-7\".zfill(%A)", 1, Kind::NoTrap),
    ("int_zfill", "", "let _x = 7.zfill(%A)", 1, Kind::NoTrap),
    ("repeat", "", "let _x = \"ab\".repeat(%A)", 1, Kind::NoTrap),
    ("with_capacity", "", "let _x: List[Int] = List.with_capacity(%A)", 1, Kind::NoTrap),
    ("take", "", "let _x = [1, 2, 3].take(%A)", 1, Kind::NoTrap),
    ("drop", "", "let _x = [1, 2, 3].drop(%A)", 1, Kind::NoTrap),
    ("chunks", "", "let _x = [1, 2, 3].chunks(%A)", 1, Kind::NoTrap),
    ("windows", "", "let _x = [1, 2, 3].windows(%A)", 1, Kind::NoTrap),
    ("png_encode", "use std.png", "let _x = png.encode(png.Image{width: %A, height: %B, rgba: Buf.new(4)})", 2, Kind::Answers),
    ("png_encode_gray", "use std.png", "let _x = png.encode_as(png.Image{width: %A, height: %B, rgba: Buf.new(4)}, png.Kind.Gray)", 2, Kind::Answers),
    ("png_encode_palette", "use std.png", "let _x = png.encode_as(png.Image{width: %A, height: %B, rgba: Buf.new(4)}, png.Kind.Palette)", 2, Kind::Answers),
    ("plane_from_bytes", "use std.plane", "let _x = plane.from_bytes(%A, %B, 1, Bytes.of([1, 2]), 0.to[U8]())", 2, Kind::Answers),
    ("plane_from_bytes_n", "use std.plane", "let _x = plane.from_bytes(2, 2, %A, Bytes.of([1, 2]), 0.to[U8]())", 1, Kind::Answers),
    ("plane_from_buf", "use std.plane", "let b: Buf[U8] = Buf.new(4)\n  let _x = plane.from_buf(%A, %B, 1, b)", 2, Kind::Answers),
    ("png_image_new", "use std.png", "let _x = png.Image.new(%A, %B)", 2, Kind::Precondition),
    ("plane_new", "use std.plane", "let _x: plane.Plane[U8] = plane.Plane.new(%A, %B, 1)", 2, Kind::Precondition),
    ("sprite_frame_new", "use std.sprite", "let _x = sprite.Frame.new(%A, %B)", 2, Kind::Precondition),
    ("gfx_image_new", "use std.gfx", "let _x = gfx.Image.new(%A, %B)", 2, Kind::Precondition),
    ("gfx_canvas_new", "use std.gfx", "let _x = gfx.Canvas.new(%A, %B)", 2, Kind::Precondition),
    ("light_to_image", "use std.light", "let _x = light.to_image(Buf.new(4), %A, %B)", 2, Kind::Precondition),
    ("texc_decode_bc1", "use std.texc", "let _x = texc.decode_bc1(Bytes.of([1]), %A, %B)", 2, Kind::Precondition),
];

fn first_error(text: &str) -> String {
    text.lines().find(|l| l.starts_with("error")).unwrap_or("").to_string()
}

#[test]
fn the_edges_of_int_do_not_trap_where_the_function_answers() {
    let jobs: Vec<(usize, &str, &str)> = PROBES
        .iter()
        .enumerate()
        .flat_map(|(i, p)| {
            let bs: Vec<&str> = if p.3 == 2 { VALUES.to_vec() } else { vec![""] };
            VALUES.iter().flat_map(move |a| bs.clone().into_iter().map(move |b| (i, *a, b)))
        })
        .collect();
    sweep("boundary-values", jobs, |i, a, b| {
        let (label, imports, stmt, _, kind) = PROBES[i];
        (label, imports, stmt.to_string(), kind, a, b)
    });
}

/// 9.661: the functions that build a size from a count answer a count of 2^40 or more at once with `out of memory` (or their `requires`), whatever the back end of the library: the
/// interpreter runs each; none of them may loop over the count, allocate for it, or overflow on the way (the probes are killed after `SIQ_TEST_LIMIT` seconds, and fail).
#[test]
fn a_huge_count_is_out_of_memory_at_once_and_never_a_loop() {
    let jobs: Vec<(usize, &str, &str)> = HUGE.iter().enumerate().flat_map(|(i, _)| COUNTS.iter().map(move |a| (i, *a, ""))).collect();
    sweep("boundary-values-huge", jobs, |i, a, b| {
        let (label, imports, stmt) = HUGE[i];
        (label, imports, stmt.to_string(), Kind::Counts, a, b)
    });
}

/// Runs the programs of `jobs` four at a time and fails with the list of those that ended in a way their `Kind` does not allow.
fn sweep<'a>(tag: &str, jobs: Vec<(usize, &'a str, &'a str)>, probe: impl Fn(usize, &'a str, &'a str) -> (&'static str, &'static str, String, Kind, &'a str, &'a str) + Sync) {
    let next = Mutex::new(0usize);
    let bad = Mutex::new(Vec::<String>::new());
    let dir = common::scratch(tag);
    std::thread::scope(|s| {
        for w in 0..4 {
            let dir = dir.join(format!("w{w}"));
            std::fs::create_dir_all(&dir).unwrap();
            let (jobs, next, bad, probe) = (&jobs, &next, &bad, &probe);
            s.spawn(move || loop {
                let k = {
                    let mut n = next.lock().unwrap();
                    let k = *n;
                    *n += 1;
                    k
                };
                let Some(&(i, a, b)) = jobs.get(k) else { break };
                let (label, imports, stmt, kind, a, b) = probe(i, a, b);
                // A value passes through `hide`, so the call stays one for the run time: a literal that fails a `requires` is refused at compile time (E0518).
                let body = stmt.replace("%A", &format!("hide({a})")).replace("%B", &format!("hide({b})"));
                let src = format!("{imports}\nfn hide(x: Int) -> Int {{\n  x\n}}\nfn main() {{\n  {body}\n  print(\"ok\")\n}}\n");
                let f = dir.join("p.sq");
                std::fs::write(&f, src).unwrap();
                let o = common::siq_in(&dir, &["run", "p.sq"]);
                let err = first_error(&o.stderr);
                let ok = o.status == 0 && o.stdout.trim() == "ok";
                let memory = err.starts_with("error: out of memory");
                let allowed = match kind {
                    Kind::NoTrap => ok || memory,
                    Kind::Answers => ok,
                    Kind::Precondition => {
                        ok || memory
                            || err.starts_with("error: integer overflow")
                            || err.starts_with("error: bad buffer length")
                            // A contract of the function (`requires`, 9.823): an argument it refuses is an answer too.
                            || err.starts_with("error: requires #")
                            // `gfx.Image.new` (round 10) says in words that the product of the sides does not fit.
                            || err.contains("does not fit an Int (the size of an image is the product of its sides)")
                            // The shared check of `math.area_len` (`png.Image.new`, `plane.Plane.new`, `sprite.Frame.new`): a size past `math.MAX_SAMPLES` or a negative one is refused with a message of its own.
                            || err.contains("is too large (at most ")
                            || err.contains("must not be negative, and the last number must be at least 1")
                    }
                    // A count: the value, or `out of memory`, or the `requires` of a function that does not take it (a negative scale), or `bad buffer length` of `Buf.new`; never an arithmetic trap.
                    Kind::Counts => ok || memory || err.starts_with("error: requires") || err.starts_with("error: bad buffer length"),
                };
                if !allowed {
                    bad.lock().unwrap().push(format!("{label}({a}, {b}): status {} {err}", o.status));
                }
            });
        }
    });
    let bad = bad.into_inner().unwrap();
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}
