//! 9.643 (F-016, F-017): the size, width and count arguments of the library at the edges of `Int`. A generated program for each function and each value (`Int.min_value()`,
//! -1, 0, 2^31 - 1, 2^62, `Int.max_value()`, and every pair of them for two sizes): what a function that returns a `Res` or a text of any width must never do is trap on
//! arithmetic (`width - self.len()` of `Int.min_value()`, `w * h * 4` of 2^31 - 1 by 2^31 - 1 were two such traps). A size that cannot be made is `out of memory` (9.629); a
//! constructor that multiplies sizes (`png.Image.new`, `plane.Plane.new`, `gfx.Image.new`, `sprite.Frame.new`) keeps the precondition of `siq topic bytes`: a product that does
//! not fit in `Int` is `integer overflow`, and the table below says so for each; any other end is a new behaviour and fails the test.

mod common;

use std::sync::Mutex;

const MIN: &str = "Int.min_value()";
const MAX: &str = "Int.max_value()";
const VALUES: &[&str] = &[MIN, "-1", "0", "2147483647", "4611686018427387904", MAX];

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    /// Never ends but with status 0 (answers `err`, or a text, or the value) or `out of memory`: no arithmetic trap whatever the argument.
    NoTrap,
    /// Answers with a `Res` (or a value) for every argument: status 0, nothing else.
    Answers,
    /// May end with `integer overflow` (a product of sizes) or `out of memory`, `bad buffer length`, a message of its own precondition, no other trap.
    Precondition,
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
    let next = Mutex::new(0usize);
    let bad = Mutex::new(Vec::<String>::new());
    let dir = common::scratch("boundary-values");
    std::thread::scope(|s| {
        for w in 0..4 {
            let dir = dir.join(format!("w{w}"));
            std::fs::create_dir_all(&dir).unwrap();
            let (jobs, next, bad) = (&jobs, &next, &bad);
            s.spawn(move || loop {
                let k = {
                    let mut n = next.lock().unwrap();
                    let k = *n;
                    *n += 1;
                    k
                };
                let Some(&(i, a, b)) = jobs.get(k) else { break };
                let (label, imports, stmt, _, kind) = PROBES[i];
                let body = stmt.replace("%A", a).replace("%B", b);
                let src = format!("{imports}\nfn main() {{\n  {body}\n  print(\"ok\")\n}}\n");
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
                            || err.starts_with("error: plane: the size must not be negative")
                    }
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
