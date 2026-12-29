//! The safety net for flat storage of plain-data structs in `List` (9.20, stage S1a). The layout of the elements of a
//! `List[Struct]` (a heap object per element today, a row of the list tomorrow) is invisible to the language, so every
//! program in `tests/flatlist/` prints the same on every back end and under every oracle, before and after any layout change:
//! `rowargs.sq` and `trap_rowarg.sq` (an element handed to a function that stays a call), `moves.sq`, `trap_move.sq` and `trap_swap.sq` (rows that move or change places),
//! `texts.sq`, `text_tasks.sq`, `trap_text.sq` and `trap_text_mid.sq` (9.1096: rows that hold texts, whose references a copy, a store, a removal, a slice, a sort, a thread and a trap must keep right), `branches.sq` (an element that only some branches use is built in those branches), `pops.sq` and `trap_remove.sq` (9.20 S2e: the join of an `Opt` that a `match` takes apart is skipped, and a `pop` or `remove` of a flat list whose element is read by fields makes no object), `sortmut.sq` (9.20 S2d: `sort_by_mut` moves the rows by the cycles of the permutation, in the list itself), `pairs.sq` (9.20 S2a: a loop over `zip` or `enumerate` reads the source lists and no list of pairs is built), `tuple_words.sq` (the scalar parts of a flat tuple behind a struct, whose word in the row is not their number: read alone, updated one by one), `sink.sq` (9.20 S1e: an element read in one block and put into a list in another), `lcache.sq` (9.20 S1e: the allocator's cache of freed large blocks), `evict.sq` (9.20 S2h: more freed blocks and more bytes than that cache holds in a flat build), `last_owner.sq` (9.20 S2h: tasks that copy a list of rows with texts which others give up at the same time), `fuse.sq` and `trap_fuse*.sq` (9.20 S1c: row copies and struct fields into rows), `alias.sq` (value semantics under aliasing, copies out of the list, in-place field updates, swaps, growth, closures, narrow
//! fields, mutation while indexing), `order.sq` (push, pop, insert, remove, reverse, `sort_by` stability, slices, `+`, windows,
//! chunks, filter, map, zip, `==`, Show, hash, nested lists, a large list), `floats.sq` (NaN and `-0.0` in `==`, hash and sorting,
//! `F32` fields, closures that capture an element, `match` on an element) and two programs that trap in the middle of an update
//! (`trap_index.sq`, `trap_div.sq`). The `.out` files were made by the interpreter before any layout change (a trapping program
//! ends with the line `trap: MESSAGE`). Checked on the interpreter (optimized, `--no-opt`, `--always-copy`), natively (optimizer
//! on and off, `--check-leaks`), on wasm and under qemu for `linux-arm64` and `linux-riscv64` where they are there. A backend
//! that has no runtime for a trap prints its stdout only for the trapping programs.

mod common;

use std::process::Command;

fn lf(s: &str) -> String {
    s.replace("\r\n", "\n")
}

/// name, source, recorded output
const PROGRAMS: [(&str, &str, &str); 38] = [
    ("alias", include_str!("flatlist/alias.sq"), include_str!("flatlist/alias.out")),
    ("order", include_str!("flatlist/order.sq"), include_str!("flatlist/order.out")),
    ("floats", include_str!("flatlist/floats.sq"), include_str!("flatlist/floats.out")),
    ("trap_index", include_str!("flatlist/trap_index.sq"), include_str!("flatlist/trap_index.out")),
    ("trap_div", include_str!("flatlist/trap_div.sq"), include_str!("flatlist/trap_div.out")),
    ("rows", include_str!("flatlist/rows.sq"), include_str!("flatlist/rows.out")),
    ("tasks", include_str!("flatlist/tasks.sq"), include_str!("flatlist/tasks.out")),
    ("fuse", include_str!("flatlist/fuse.sq"), include_str!("flatlist/fuse.out")),
    ("trap_fuse", include_str!("flatlist/trap_fuse.sq"), include_str!("flatlist/trap_fuse.out")),
    ("trap_fuse_set", include_str!("flatlist/trap_fuse_set.sq"), include_str!("flatlist/trap_fuse_set.out")),
    ("lcache", include_str!("flatlist/lcache.sq"), include_str!("flatlist/lcache.out")),
    ("evict", include_str!("flatlist/evict.sq"), include_str!("flatlist/evict.out")),
    ("last_owner", include_str!("flatlist/last_owner.sq"), include_str!("flatlist/last_owner.out")),
    ("sink", include_str!("flatlist/sink.sq"), include_str!("flatlist/sink.out")),
    ("pairs", include_str!("flatlist/pairs.sq"), include_str!("flatlist/pairs.out")),
    ("sortmut", include_str!("flatlist/sortmut.sq"), include_str!("flatlist/sortmut.out")),
    ("pops", include_str!("flatlist/pops.sq"), include_str!("flatlist/pops.out")),
    ("trap_remove", include_str!("flatlist/trap_remove.sq"), include_str!("flatlist/trap_remove.out")),
    ("tuples", include_str!("flatlist/tuples.sq"), include_str!("flatlist/tuples.out")),
    ("tuple_words", include_str!("flatlist/tuple_words.sq"), include_str!("flatlist/tuple_words.out")),
    ("branches", include_str!("flatlist/branches.sq"), include_str!("flatlist/branches.out")),
    ("texts", include_str!("flatlist/texts.sq"), include_str!("flatlist/texts.out")),
    ("text_tasks", include_str!("flatlist/text_tasks.sq"), include_str!("flatlist/text_tasks.out")),
    ("trap_text", include_str!("flatlist/trap_text.sq"), include_str!("flatlist/trap_text.out")),
    ("trap_text_mid", include_str!("flatlist/trap_text_mid.sq"), include_str!("flatlist/trap_text_mid.out")),
    ("rowargs", include_str!("flatlist/rowargs.sq"), include_str!("flatlist/rowargs.out")),
    ("moves", include_str!("flatlist/moves.sq"), include_str!("flatlist/moves.out")),
    ("trap_rowarg", include_str!("flatlist/trap_rowarg.sq"), include_str!("flatlist/trap_rowarg.out")),
    ("trap_swap", include_str!("flatlist/trap_swap.sq"), include_str!("flatlist/trap_swap.out")),
    ("trap_move", include_str!("flatlist/trap_move.sq"), include_str!("flatlist/trap_move.out")),
    ("trap_swap_late", include_str!("flatlist/trap_swap_late.sq"), include_str!("flatlist/trap_swap_late.out")),
    ("chain", include_str!("flatlist/chain.sq"), include_str!("flatlist/chain.out")),
    ("waits", include_str!("flatlist/waits.sq"), include_str!("flatlist/waits.out")),
    ("big_texts", include_str!("flatlist/big_texts.sq"), include_str!("flatlist/big_texts.out")),
    ("frames", include_str!("flatlist/frames.sq"), include_str!("flatlist/frames.out")),
    ("trap_frame", include_str!("flatlist/trap_frame.sq"), include_str!("flatlist/trap_frame.out")),
    ("taken", include_str!("flatlist/taken.sq"), include_str!("flatlist/taken.out")),
    ("room", include_str!("flatlist/room.sq"), include_str!("flatlist/room.out")),
];

/// What a run printed: stdout, then `trap: MESSAGE` when it ended with a trap.
fn record(stdout: &str, trap: Option<String>) -> String {
    let mut s = lf(stdout);
    if let Some(m) = trap {
        s += &format!("trap: {m}\n");
    }
    s
}

fn stdout_of(recorded: &str) -> String {
    recorded.lines().filter(|l| !l.starts_with("trap: ")).map(|l| format!("{l}\n")).collect()
}

fn interp(name: &str, src: &str, flags: &[&str]) -> String {
    let (out, trap) = common::interp_full(src, flags).unwrap_or_else(|| panic!("{name} does not compile"));
    record(&out, trap)
}

#[test]
fn the_interpreter_prints_the_recorded_lines() {
    for (name, src, want) in PROGRAMS {
        assert_eq!(interp(name, &lf(src), &[]), lf(want), "{name}");
    }
}

#[test]
fn the_interpreter_prints_the_same_without_the_optimizer_and_with_every_update_a_copy() {
    for (name, src, want) in PROGRAMS {
        for flags in [vec!["--no-opt"], vec!["--always-copy"], vec!["--always-copy", "--no-opt"]] {
            // `lcache` and `evict` make lists of millions of words, `big_texts` texts of 70,000 bytes: a copy for every update is not a test of anything there.
            if ["lcache", "evict", "big_texts"].contains(&name) && flags.contains(&"--always-copy") {
                continue;
            }
            assert_eq!(interp(name, &lf(src), &flags), lf(want), "{name} {flags:?}");
        }
    }
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn native_code_prints_the_same_with_and_without_the_optimizer() {
    for (name, src, want) in PROGRAMS {
        for flags in [vec!["--check-leaks", "--verify"], vec!["--no-opt", "--check-leaks"], vec!["--no-flat-lists", "--check-leaks", "--verify"], vec!["--no-flat-lists", "--no-opt", "--check-leaks"], vec!["--flat-lists", "--disable-pass=flatrows", "--check-leaks"]] {
            // (The last one: rows stay whole elements that are read and put into a list, so `!noalloc` code that reads one is refused, as it should be: without the promise there.)
            let whole = flags.contains(&"--disable-pass=flatrows");
            let src = if whole { lf(src).replace(" !noalloc", "") } else { lf(src) };
            let exe = common::build_exe(name, &src, &flags).unwrap_or_else(|e| panic!("{name} {flags:?}: {e}"));
            let out = common::run_exe(&exe, &[]);
            let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
            let trap = if out.status.code() == Some(0) { None } else { Some(common::trap_message(&stderr)) };
            let got = record(&String::from_utf8_lossy(&out.stdout), trap);
            assert_eq!(got, lf(want), "{name} {flags:?}: status {:?}, stderr {stderr}", out.status.code());
            if want.contains("trap: ") {
                assert_ne!(out.status.code(), Some(0), "{name} {flags:?}");
            } else {
                assert_eq!((out.status.code(), stderr.as_str()), (Some(0), ""), "{name} {flags:?}");
            }
            let _ = std::fs::remove_dir_all(exe.parent().unwrap());
        }
    }
}

/// 9.20 S2a: the call of `List.zip` or `List.enumerate` whose list of pairs only a loop reads is gone from the optimized program (`opt.pair_fuse`), and stays with
/// `nofuse` and where the list is kept, passed on, or a source is changed while the loop runs; the program prints the same either way.
#[test]
fn a_list_of_pairs_that_only_a_loop_reads_is_not_built() {
    let src = lf(include_str!("flatlist/pairs.sq"));
    let dir = common::program("pairs.sq", &src);
    // Without the clones of `opt.clone_args` (9.93): a copy of `first_over` per constant limit would be counted as a call site of its own.
    let count = |flag: &str| {
        let o = common::siq_in(&dir, &["sir", "pairs.sq", flag, "--disable-pass=clone_args"]);
        assert_eq!(o.status, 0, "{flag}: {}{}", o.stdout, o.stderr);
        o.stdout.matches("call List.zip[").count() + o.stdout.matches("call List.enumerate[").count()
    };
    let (on, off) = (count("--opt=all"), count("--opt=all,nofuse"));
    // What stays: the pair lists that are kept or passed on (`z`, `zip(..).enumerate()`, `map(..).len()`), the three loops over a list that the program changes while the loop runs or later, and the combinators whose list of pairs a second use also reads.
    assert_eq!((on, off), (10, 35), "calls left with the pass and without it");
    let _ = std::fs::remove_dir_all(&dir);
}

/// 9.20 S2e: a loop that pops a list until it is empty makes no `Opt` (`vsplit` and `thread_cond`), and with `--flat-lists` the row goes by `List.drop_at` with the fields read
/// before it (no pair, no object); without the flag it stays a `List.remove`.
#[test]
fn a_pop_loop_makes_no_option_and_no_row_object() {
    let src = "struct V {\n    a: Int\n    b: Int\n}\n\nfn main() {\n    var xs: List[V] = []\n    for i in 0..10 {\n        xs.push(V { a: i, b: i * 2 })\n    }\n    var h = 0\n    while true {\n        match xs.pop() {\n            some(v) => h += v.a + v.b\n            none => break\n        }\n    }\n    print(\"{h}\")\n}\n";
    let dir = common::program("poploop.sq", src);
    let dump = |flag: &str| {
        let o = common::siq_in(&dir, &["sir", "poploop.sq", flag]);
        assert_eq!(o.status, 0, "{flag}: {}{}", o.stdout, o.stderr);
        o.stdout
    };
    // The function `main` of the dump (`List.pop` itself is in it too, as a function nobody calls inlined).
    let main_of = |text: String| {
        let at = text.find("fn main").expect("no main");
        let end = text[at..].find("\n}\n").map_or(text.len(), |e| at + e);
        text[at..end].to_string()
    };
    let boxed = main_of(dump("--opt=all"));
    let flat = main_of(dump("--opt=all,flat"));
    for (name, text) in [("boxed", &boxed), ("flat", &flat)] {
        assert!(!text.contains("variant Opt") && !text.contains(" tag "), "{name}: an Opt is still made:\n{text}");
    }
    assert!(flat.contains("List.drop_at") && !flat.contains("List.remove"), "flat:\n{flat}");
    assert!(boxed.contains("List.remove") && !boxed.contains("List.drop_at"), "boxed:\n{boxed}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// An element of a flat list that only some branches use is built there, once in each, and never where it was read (`opt.sink_flat_structs`); one that is used in two places of the same
/// run, or in a loop inside, is built once, where it was read.
/// A struct that is already just before the push that takes it is not "moved" there (`opt.sink_flat_reads`): the move changed nothing, was counted as a change on every
/// round, and ran the optimizer to its limit (a flat self-build took 23 percent longer than a boxed one, 3 percent without it).
#[test]
fn a_struct_already_before_its_push_is_not_moved_again() {
    let src = "struct V {\n    a: Int\n    b: Int\n}\n\nfn main() {\n    var xs: List[V] = []\n    for i in 0..10 {\n        xs.push(V { a: i, b: i * 2 })\n    }\n    var h = 0\n    for x in xs {\n        h += x.a + x.b\n    }\n    print(\"{h}\")\n}\n";
    let dir = common::program("settle.sq", src);
    let o = common::siq_in(&dir, &["sir", "settle.sq", "--opt=all,flat", "--opt-stats"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    let fired = o.stderr.lines().find_map(|l| l.strip_prefix("OPT-STAT: pass:flatrows ")).unwrap_or_else(|| panic!("no count of flatrows: {}", o.stderr));
    assert_eq!(fired.trim(), "0", "flatrows reports a change in a program it has nothing to change in");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_row_is_built_in_the_branch_that_uses_it() {
    let dir = common::program("branches.sq", &lf(include_str!("flatlist/branches.sq")));
    // (`row_args` hands these elements over by their fields, which leaves some of them no object to place.)
    let o = common::siq_in(&dir, &["sir", "branches.sq", "--opt=all,flat,flattup", "--disable-pass=row_args"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    // The blocks of a function that build a `P`, and the block that reads the element.
    let blocks = |name: &str| {
        let at = o.stdout.find(&format!("\nfn {name} ")).unwrap_or_else(|| panic!("no {name}"));
        let text = &o.stdout[at + 1..];
        let (mut block, mut built, mut read) = (String::new(), vec![], vec![]);
        for l in text[..text.find("\n}").unwrap()].lines() {
            if !l.starts_with(' ') {
                block = l.split('(').next().unwrap().to_string();
            }
            if l.contains("= struct P(") {
                built.push(block.clone());
            }
            if l.contains("List.fldu.0(") {
                read.push(block.clone());
            }
        }
        (built, read)
    };
    for (name, sites, sunk) in [("best", 2, true), ("unused", 1, true), ("twice", 1, false), ("inner", 1, false)] {
        let (built, read) = blocks(name);
        assert_eq!((built.len(), read.len()), (sites, 1), "{name}: {built:?} {read:?}");
        assert_eq!(!built.contains(&read[0]), sunk, "{name}: {built:?} {read:?}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The word `noalloc` in a text is not a function that says `!noalloc`: a flat build proves nothing then (the proof optimizes the program a second time, a quarter of the build of the
/// compiler). With such a function the proof runs.
#[cfg(all(target_arch = "x86_64", any(windows, target_os = "linux")))]
#[test]
fn a_flat_build_without_noalloc_code_makes_no_proof() {
    let text = "fn main() {\n    print(\"noalloc\")\n}\n";
    let marked = "fn f(x: Int) -> Int !noalloc {\n    x + 1\n}\n\nfn main() {\n    print(f(1))\n}\n";
    for (src, proof) in [(text, false), (marked, true)] {
        let dir = common::program("p.sq", src);
        let exe = dir.join("p.exe").to_string_lossy().into_owned();
        let o = common::siq_in(&dir, &["build", "p.sq", "-o", &exe, "--flat-lists", "--time-passes"]);
        assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
        assert_eq!(o.stderr.contains("flat-lists proof"), proof, "{}", o.stderr);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// 9.20 S2h: with `--flat-lists` an element goes to a function that only reads it as its fields (`opt.row_args`), an element taken out and put in again makes neither object nor pair
/// (`List.drop_at`, `List.insert_at`), and two rows with texts change places by `List.swap_rows` behind the two tests of the indexes. Without the flag none of it happens.
#[test]
fn rows_go_to_functions_and_move_without_an_object() {
    let src = "struct P {\n    a: Int\n    b: Int\n}\n\nstruct T {\n    id: Int\n    name: Str\n}\n\nfn sum(p: P, n: Int) -> Int {\n    if n <= 0 { p.b } else { sum(p, n - 1) + p.a }\n}\n\nfn give(p: P, n: Int) -> P {\n    if n <= 0 { p } else { give(p, n - 1) }\n}\n\nfn calls(xs: List[P], i: Int) -> Int {\n    sum(xs[i], 3)\n}\n\nfn whole(xs: List[P], i: Int) -> Int {\n    give(xs[i], 3).a\n}\n\nfn moved(mut xs: List[P], i: Int, j: Int) {\n    let e = xs.remove(i)\n    xs.insert(j, e)\n}\n\nfn swapped(mut xs: List[T], i: Int, j: Int) {\n    let t = xs[i]\n    xs[i] = xs[j]\n    xs[j] = t\n}\n\nfn main() {\n    var xs: List[P] = []\n    var ts: List[T] = []\n    for i in 0..10 {\n        xs.push(P { a: i, b: i * 2 })\n        ts.push(T { id: i, name: \"n{i}\" })\n    }\n    moved(mut xs, 1, 2)\n    swapped(mut ts, 1, 2)\n    print(\"{calls(xs, 3)} {whole(xs, 4)} {ts[1].id}\")\n}\n";
    let dir = common::program("rowmoves.sq", src);
    let dump = |flags: &[&str]| {
        let o = common::siq_in(&dir, &[&["sir", "rowmoves.sq"], flags].concat());
        assert_eq!(o.status, 0, "{flags:?}: {}{}", o.stdout, o.stderr);
        o.stdout
    };
    let body = |text: &str, name: &str| {
        let at = text.find(&format!("fn {name} ")).unwrap_or_else(|| panic!("no {name}:\n{text}"));
        let end = text[at..].find("\n}\n").map_or(text.len(), |e| at + e);
        text[at..end].to_string()
    };
    let flat = dump(&["--opt=all,flat,flattup"]);
    let calls = body(&flat, "calls");
    assert!(!calls.contains("struct P") && calls.contains("call ") && calls.contains("List.fld.0"), "{calls}");
    let whole = body(&flat, "whole");
    assert!(whole.contains("struct P"), "{whole}");
    let moved = body(&flat, "moved");
    assert!(moved.contains("List.drop_at") && moved.contains("List.insert_at") && !moved.contains("List.insert(") && !moved.contains("List.remove"), "{moved}");
    let swapped = body(&flat, "swapped");
    assert!(swapped.contains("List.swap_rows") && !swapped.contains("List.set") && swapped.matches("List.fld.0").count() == 2, "{swapped}");
    let off = body(&dump(&["--opt=all,flat,flattup", "--disable-pass=row_args"]), "calls");
    assert!(off.contains("struct P"), "{off}");
    let boxed = dump(&["--opt=all"]);
    assert!(!boxed.contains("List.swap_rows") && !boxed.contains("List.insert_at") && !boxed.contains("List.fld.0(v0, v1)"), "{boxed}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// 9.20 S2i: `--flat-lists=scalars` keeps a struct that holds a text an object and is `--flat-lists` for everything else; the variable says the same, and so does the layout that would be the default.
#[test]
fn rows_of_scalars_only_are_a_layout_of_their_own() {
    let texts = "struct T {\n    id: Int\n    name: Str\n}\n\nfn main() {\n    var ts: List[T] = []\n    for i in 0..10 {\n        ts.push(T { id: i, name: \"n{i}\" })\n    }\n    let u = ts[3]\n    ts[4] = u\n    var n = 0\n    for t in ts {\n        n += t.id + t.name.len()\n    }\n    print(\"{n} {ts.filter(|t| t.id == 3).len()}\")\n}\n";
    let plain = texts.replace("name: Str", "name: Float").replace("\"n{i}\"", "0.5").replace("t.name.len()", "t.name.to[Int]()");
    let dir = common::program("t.sq", texts);
    std::fs::write(dir.join("p.sq"), &plain).unwrap();
    let sir = |file: &str, flag: &str| {
        let o = common::siq_in(&dir, &["sir", file, flag]);
        assert_eq!(o.status, 0, "{file} {flag}: {}{}", o.stdout, o.stderr);
        o.stdout
    };
    let (boxed, all, scalars) = ("--opt=all", "--opt=all,flat,flattup", "--opt=all,flat,flattup,flatscalars");
    assert_eq!(sir("t.sq", scalars), sir("t.sq", boxed), "a struct with a text is no row");
    assert_ne!(sir("t.sq", all), sir("t.sq", boxed));
    assert_eq!(sir("p.sq", scalars), sir("p.sq", all), "a struct of scalars is a row in both");
    assert_ne!(sir("p.sq", scalars), sir("p.sq", boxed));
    let image = |file: &str, flags: &[&str], env: Option<&str>| {
        let args = [&["build", file, "--target", "linux", "-o", "x.elf"], flags].concat();
        let o = match env {
            Some(v) => common::siq_in_env(&dir, &args, "SIQ_FLAT_LISTS", std::ffi::OsStr::new(v)),
            None => common::siq_in(&dir, &args),
        };
        assert_eq!(o.status, 0, "{file} {flags:?} {env:?}: {}{}", o.stdout, o.stderr);
        std::fs::read(dir.join("x.elf")).unwrap()
    };
    for file in ["t.sq", "p.sq"] {
        let want = image(file, &["--flat-lists=scalars"], None);
        assert_eq!(want, image(file, &[], Some("scalars")), "{file}");
        assert_eq!(want, image(file, &[], Some("default")), "{file}");
        assert_eq!(want, image(file, &["--flat-lists=scalars"], Some("1")), "{file}: the flag wins");
        assert_ne!(want, image(file, &["--no-flat-lists"], Some("scalars")), "{file}: the flag wins");
        let both = image(file, &["--flat-lists"], None);
        assert_eq!(both, image(file, &[], Some("1")), "{file}");
        assert_eq!(want == both, file == "p.sq", "{file}");
    }
    let o = common::siq_in(&dir, &["build", "p.sq", "--flat-lists=rows"]);
    assert!(o.status != 0 && o.stderr.contains("unknown option"), "{}{}", o.stdout, o.stderr);
    let _ = std::fs::remove_dir_all(&dir);
}

/// 9.20 S2i: a recursion that takes an element goes as deep with rows as with objects (its caller makes the struct in its own frame, `struct.frame`), and one that takes a new element at each
/// level about two thirds as deep, however many fields there are (`opt.whole_rows`). By fields the first ones ended at a tenth of these depths.
#[cfg(all(target_arch = "x86_64", any(windows, target_os = "linux")))]
#[test]
fn a_recursion_over_elements_keeps_its_depth() {
    let fields: Vec<String> = (0..12).map(|i| format!("f{i}")).collect();
    let decl: String = fields.iter().map(|f| format!("    {f}: Int\n")).collect();
    let init = fields.iter().enumerate().map(|(i, f)| format!("{f}: i + {i}")).collect::<Vec<_>>().join(", ");
    let sum = |n: usize| fields[..n].iter().map(|f| format!("p.{f}")).collect::<Vec<_>>().join(" + ");
    let src = format!(
        "struct P {{\n{decl}}}\n\nfn after(p: P, k: Int) -> Int {{\n    if k <= 0 {{ return 0 }}\n    (after(p, k - 1) + {all}) % 1000\n}}\n\nfn last(p: P, k: Int) -> Int {{\n    if k <= 0 {{ return {five} }}\n    last(p, k - 1) % 1000 + 1\n}}\n\nfn ho(p: P, k: Int) -> Int {{\n    if k <= 0 {{ return p.f0 }}\n    (go(p, k - 1) + {five}) % 1000\n}}\n\nfn go(p: P, k: Int) -> Int {{\n    if k <= 0 {{ return p.f1 }}\n    ho(p, k - 1) % 1000 + 1\n}}\n\nfn next(xs: List[P], p: P, k: Int) -> Int {{\n    if k <= 0 {{ return p.f0 }}\n    (next(xs, xs[k % 4], k - 1) + {all}) % 1000\n}}\n\nfn main() {{\n    var xs: List[P] = []\n    for i in 0..4 {{\n        xs.push(P {{ {init} }})\n    }}\n    print(\"{{after(xs[1], 400000)}} {{last(xs[2], 400000)}} {{go(xs[3], 400000)}} {{next(xs, xs[0], 130000)}}\")\n}}\n",
        all = sum(12),
        five = sum(5)
    );
    let mut seen = vec![];
    for flag in ["--no-flat-lists", "--flat-lists=scalars", "--flat-lists"] {
        let exe = common::build_exe("depth", &src, &[flag, "--check-leaks"]).unwrap_or_else(|e| panic!("{flag}: {e}"));
        let out = common::run_exe(&exe, &[]);
        assert_eq!(out.status.code(), Some(0), "{flag}: {}", String::from_utf8_lossy(&out.stderr));
        seen.push(String::from_utf8_lossy(&out.stdout).into_owned());
        let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    }
    assert!(seen[0] == seen[1] && seen[0] == seen[2], "{seen:?}");
}

/// 9.20 S2i: what `!noalloc` code may do with an element of a list of structs of scalars. The first list is accepted by both layouts; the second is accepted with boxed elements and refused with
/// rows, because the element is needed as an object (docs/performance.md): a build of the default layout falls back to boxed elements for those.
#[cfg(all(target_arch = "x86_64", any(windows, target_os = "linux")))]
#[test]
fn what_noalloc_code_may_do_with_an_element() {
    let head = "struct P {\n    x: Int\n    y: Int\n    z: Float\n}\n\n";
    let tail = "\nfn main() {\n    let xs = [P { x: 1, y: 2, z: 0.5 }, P { x: 3, y: 4, z: 1.5 }, P { x: 5, y: 6, z: 2.5 }]\n    print(\"{f(xs, 1)}\")\n}\n";
    let both = [
        ("recursion that is noalloc", "fn g(p: P, n: Int) -> Int !noalloc {\n    if n > 0 { g(p, n - 1) + 1 } else { p.x }\n}\n\nfn f(xs: List[P], i: Int) -> Int !noalloc {\n    g(xs[i], 3)\n}\n", "6"),
        ("ring", "fn g(p: P, n: Int) -> Int {\n    if n > 0 { h(p, n - 1) + 1 } else { p.x }\n}\n\nfn h(p: P, n: Int) -> Int {\n    if n > 0 { g(p, n - 1) + p.y } else { p.x }\n}\n\nfn f(xs: List[P], i: Int) -> Int !noalloc {\n    g(xs[i], 3)\n}\n", "9"),
        ("next element", "fn g(xs: List[P], p: P, n: Int) -> Int !noalloc {\n    if n > 0 { g(xs, xs[n], n - 1) + p.y } else { p.x }\n}\n\nfn f(xs: List[P], i: Int) -> Int !noalloc {\n    g(xs, xs[i], 2)\n}\n", "13"),
        ("block", "fn g(p: P, n: Int) -> Int {\n    if n > 0 { g(p, n - 1) + 1 } else { p.x }\n}\n\nfn f(xs: List[P], i: Int) -> Int {\n    var r = 0\n    noalloc { r = g(xs[i], 3) }\n    r\n}\n", "6"),
        ("kept over a loop", "fn f(xs: List[P], i: Int) -> Int !noalloc {\n    let a = xs[i]\n    var t = 0\n    for p in xs {\n        t += p.x * a.y\n    }\n    t\n}\n", "36"),
    ];
    let refused = [
        ("the best so far", "fn f(xs: List[P], i: Int) -> Int !noalloc {\n    var best = xs[0]\n    for p in xs {\n        if p.x * i > best.x { best = p }\n    }\n    best.y\n}\n", "6"),
        ("given back", "fn g(xs: List[P], i: Int) -> P !noalloc {\n    xs[i]\n}\n\nfn f(xs: List[P], i: Int) -> Int !noalloc {\n    g(xs, i).x\n}\n", "3"),
        ("given back by a recursion", "fn g(p: P, n: Int) -> P {\n    if n > 0 { g(p, n - 1) } else { p }\n}\n\nfn f(xs: List[P], i: Int) -> Int !noalloc {\n    g(xs[i], 3).x\n}\n", "3"),
        ("get", "fn f(xs: List[P], i: Int) -> Int !noalloc {\n    match xs.get(i) {\n        some(p) => p.x\n        none => 0\n    }\n}\n", "3"),
    ];
    for (accepted, list) in [(true, &both[..]), (false, &refused[..])] {
        for (name, body, want) in list {
            let dir = common::program("p.sq", &format!("{head}{body}{tail}"));
            let exe = dir.join(if cfg!(windows) { "p.exe" } else { "p.out" });
            let build = |flag: &str, env: &str| common::siq_in_env(&dir, &["build", "p.sq", "-o", &exe.to_string_lossy(), flag, "--check-leaks"], "SIQ_FLAT_LISTS", std::ffi::OsStr::new(env));
            for (flag, env, ok) in [("--no-flat-lists", "", true), ("--flat-lists=scalars", "", accepted), ("--check-leaks", "default", true)] {
                let o = build(flag, env);
                assert_eq!(o.status == 0, ok, "{name} {flag} {env}: {}", o.stderr);
                if ok {
                    let out = common::run_exe(&exe, &[]);
                    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), *want, "{name} {flag} {env}");
                } else {
                    assert!(o.stderr.contains("E0511") && o.stderr.contains("whole element"), "{name}: {}", o.stderr);
                }
            }
            let _ = std::fs::remove_dir_all(&dir);
        }
    }
}

/// 9.20 S2j: which loops get room for the list they fill, and which kind. The room is asked for before the loop, and only the list that may have too much is looked at afterwards.
#[test]
fn a_loop_whose_rounds_are_counted_gets_room_for_its_list() {
    let shapes = [
        ("every round", "for i in 0..n {\n        xs.push(i)\n    }", (1, 0)),
        ("either way", "for i in 0..n {\n        if i % 3 == 0 {\n            xs.push(i)\n        } else {\n            xs.push(-i)\n        }\n    }", (1, 0)),
        ("some rounds", "for i in 0..n {\n        if i % 3 == 0 {\n            xs.push(i)\n        }\n    }", (0, 1)),
        ("two a round", "for i in 0..n {\n        xs.push(i)\n        xs.push(-i)\n    }", (0, 0)),
        ("a way out", "for i in 0..n {\n        if i > 9 {\n            break\n        }\n        xs.push(i)\n    }", (0, 0)),
        ("an inner loop", "for i in 0..n {\n        for j in 0..i {\n            xs.push(j * i)\n        }\n    }", (0, 0)),
        ("not empty before", "xs.push(7)\n    for i in 0..n {\n        xs.push(i)\n    }", (0, 0)),
        ("steps of two", "var i = 0\n    while i < n {\n        xs.push(i)\n        i += 2\n    }", (0, 0)),
        ("emptied inside", "for i in 0..n {\n        if i == 4 {\n            xs = []\n        }\n        xs.push(i)\n    }", (0, 0)),
    ];
    for (name, body, want) in shapes {
        let src = format!("@inline(never)\nfn f(n: Int) -> List[Int] {{\n    var xs: List[Int] = []\n    {body}\n    xs\n}}\n\nfn main() {{\n    let xs = f(12)\n    print(\"{{xs}}\")\n}}\n");
        let dir = common::program("r.sq", &src);
        let sir = |opt: &str| {
            let o = common::siq_in(&dir, &["sir", "r.sq", opt]);
            assert_eq!(o.status, 0, "{name}: {}{}", o.stdout, o.stderr);
            o.stdout
        };
        let with = sir("--opt=all,room");
        let f = &with[with.find("fn f").unwrap_or_else(|| panic!("{name}: {with}"))..];
        let f = &f[..f.find("\n}").unwrap_or(f.len())];
        let upto = f.matches("List.room_upto").count();
        assert_eq!((f.matches("List.room").count() - upto, upto), want, "{name}: {f}");
        assert_eq!(f.matches("List.trim").count(), upto, "{name}: {f}");
        assert!(!sir("--opt=all").contains("List.room"), "{name}: the default build has no room before loops");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// 9.20 S2j: what the room does to the memory of a program, at a heap limit of 32 MiB. A list of 24 MB is filled where growth would need the old and the new block at once; lists that keep little
/// of what they had room for are held side by side (`List.trim`), more than the limit without it; and a loop with far too many rounds that ends in a trap ends in the same trap.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn room_before_a_loop_lowers_the_most_memory_and_is_given_back() {
    let fill = "fn fill(n: Int) -> List[Int] {\n    var xs: List[Int] = []\n    for i in 0..n {\n        xs.push(i)\n    }\n    xs\n}\n\nfn main() {\n    let xs = fill(3000000)\n    print(\"{xs.len()} {xs[2999999]}\")\n}\n";
    let hold = "fn few(n: Int, k: Int) -> List[Int] {\n    var xs: List[Int] = []\n    for i in 0..n {\n        if i % 1000 == k {\n            xs.push(i)\n        }\n    }\n    xs\n}\n\nfn main() {\n    var held: List[List[Int]] = []\n    for k in 0..200 {\n        held.push(few(100000, k))\n    }\n    print(\"{held.map(|h| h.len()).sum()} {held[199][99]}\")\n}\n";
    let traps = "fn f(n: Int, xs: List[Int]) -> List[Int] {\n    var ys: List[Int] = []\n    for i in 0..n {\n        ys.push(xs[i])\n    }\n    ys\n}\n\nfn main() {\n    print(\"{f(9223372036854775807, [1, 2, 3]).len()}\")\n}\n";
    // (program, room, what it prints or None for the end of the memory)
    let cases = [("fill", fill, "0", None), ("fill", fill, "1", Some("3000000 2999999\n")), ("hold", hold, "0", Some("20000 99199\n")), ("hold", hold, "1", Some("20000 99199\n"))];
    let dir = common::scratch("flat_room");
    let build = |name: &str, src: &str, room: &str| {
        std::fs::write(dir.join("p.sq"), src).unwrap();
        let o = common::siq_in_envs(&dir, &["build", "p.sq", "--no-flat-lists", "--check-leaks", "-o", "p.exe"], &[("SIQ_HEAP_LIMIT", "33554432"), ("SIQ_ROOM", room)]);
        assert_eq!(o.status, 0, "{name}: {}{}", o.stdout, o.stderr);
        common::run_exe_env(&dir.join("p.exe"), &[], &[])
    };
    for (name, src, room, want) in cases {
        let out = build(name, src, room);
        let (stdout, stderr) = (lf(&String::from_utf8_lossy(&out.stdout)), String::from_utf8_lossy(&out.stderr).into_owned());
        match want {
            Some(w) => assert_eq!((out.status.code(), stdout.as_str()), (Some(0), w), "{name}, room {room}: {stderr}"),
            None => assert!(out.status.code() != Some(0) && stderr.contains("out of memory"), "{name}, room {room}: {stdout} {stderr}"),
        }
    }
    let ends: Vec<String> = ["0", "1"].iter().map(|r| common::trap_message(&String::from_utf8_lossy(&build("traps", traps, r).stderr))).collect();
    assert!(ends[0] == ends[1] && ends[0].contains("index"), "{ends:?}");
}

/// 9.20 S2j: 2,000 lists of 130 rows (4 KiB and a little) that are all held fit under 36 MiB: their blocks are 8 KiB, not 16.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn many_lists_that_are_held_take_the_next_block_only() {
    let src = "struct P {\n    a: Int\n    b: Int\n    c: Int\n    d: Int\n}\n\nfn main() {\n    var ls: List[List[P]] = []\n    for k in 0..2000 {\n        ls.push([])\n    }\n    for i in 0..260000 {\n        ls[i % 2000].push(P { a: i, b: i, c: i, d: 1 })\n    }\n    print(\"{ls.map(|l| l.len() + l[129].a).sum()}\")\n}\n";
    let dir = common::scratch("flat_held");
    std::fs::write(dir.join("p.sq"), src).unwrap();
    let o = common::siq_in_env(&dir, &["build", "p.sq", "--flat-lists=scalars", "-o", "p.exe"], "SIQ_HEAP_LIMIT", "37748736".as_ref());
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    let out = common::run_exe_env(&dir.join("p.exe"), &[], &[]);
    assert_eq!((out.status.code(), lf(&String::from_utf8_lossy(&out.stdout))), (Some(0), "518259000\n".to_string()), "{}", String::from_utf8_lossy(&out.stderr));
}

/// Every edit of `flat_mutants.py` still matches the sources in one place (nothing is built here).
#[test]
fn the_mutants_of_the_flat_lists_still_match_the_sources() {
    let python = ["python", "python3"].into_iter().find(|p| Command::new(p).arg("--version").output().is_ok_and(|o| o.status.success())).expect("python");
    let o = Command::new(python).arg(common::root().join("compiler/tests/tools/flat_mutants.py")).arg("--check").output().unwrap();
    assert!(o.status.success(), "{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
}

/// A wrong build that hands the fields of an element over in the wrong order (`rowmut`, refused unless `SIQ_ALLOW_VEC_MUTANT=1`) changes what `rowargs.sq` prints.
#[cfg(all(target_arch = "x86_64", any(windows, target_os = "linux")))]
#[test]
fn a_wrong_order_of_the_fields_of_a_call_is_caught() {
    let dir = common::program("rowargs.sq", &lf(include_str!("flatlist/rowargs.sq")));
    let exe = dir.join(if cfg!(windows) { "m.exe" } else { "m.out" }).to_string_lossy().into_owned();
    let args = ["build", "rowargs.sq", "-o", exe.as_str(), "--flat-lists", "--opt=all,flat,flattup,rowmut"];
    assert_ne!(common::siq_in(&dir, &args).status, 0, "rowmut must be refused without SIQ_ALLOW_VEC_MUTANT=1");
    let o = common::siq_in_env(&dir, &args, "SIQ_ALLOW_VEC_MUTANT", std::ffi::OsStr::new("1"));
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    let out = common::run_exe(std::path::Path::new(&exe), &[]);
    assert_ne!(lf(&String::from_utf8_lossy(&out.stdout)), lf(include_str!("flatlist/rowargs.out")), "the golden did not catch the wrong build");
    let _ = std::fs::remove_dir_all(&dir);
}

/// 9.20 S2: deliberately wrong builds of the new passes (refused unless `SIQ_ALLOW_VEC_MUTANT=1`, like the vector-loop mutants of 9.213) change what the goldens print: the pair list as long as
/// the longer source (`pairmut_len`), the index of `enumerate` from 1 (`pairmut_idx`), and an edge threaded to the wrong target of a test of constants (`thrmut`).
#[cfg(all(target_arch = "x86_64", any(windows, target_os = "linux")))]
#[test]
fn wrong_builds_of_the_pair_fusion_and_the_threading_are_caught() {
    for (name, src, want, flag) in [
        ("pairs", include_str!("flatlist/pairs.sq"), include_str!("flatlist/pairs.out"), "--opt=all,pairmut_len"),
        ("pairs", include_str!("flatlist/pairs.sq"), include_str!("flatlist/pairs.out"), "--opt=all,pairmut_idx"),
        ("pops", include_str!("flatlist/pops.sq"), include_str!("flatlist/pops.out"), "--opt=all,thrmut"),
    ] {
        let dir = common::program(&format!("{name}.sq"), &lf(src));
        let file = format!("{name}.sq");
        let exe = dir.join(if cfg!(windows) { "m.exe" } else { "m.out" });
        let exe_s = exe.to_string_lossy().into_owned();
        let args = ["build", file.as_str(), "-o", exe_s.as_str(), flag];
        let refused = common::siq_in(&dir, &args);
        assert_ne!(refused.status, 0, "{flag}: a build with a deliberate fault must be refused without SIQ_ALLOW_VEC_MUTANT");
        let o = common::siq_in_env(&dir, &args, "SIQ_ALLOW_VEC_MUTANT", std::ffi::OsStr::new("1"));
        assert_eq!(o.status, 0, "{flag}: {}{}", o.stdout, o.stderr);
        // A wrong build may loop for ever: it is caught when it is still running after a minute.
        let mut child = Command::new(&exe).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped()).spawn().unwrap();
        let started = std::time::Instant::now();
        let finished = loop {
            if child.try_wait().unwrap().is_some() {
                break true;
            }
            if started.elapsed() > std::time::Duration::from_secs(60) {
                let _ = child.kill();
                let _ = child.wait();
                break false;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        };
        if finished {
            let out = child.wait_with_output().unwrap();
            let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
            let trap = if out.status.code() == Some(0) { None } else { Some(common::trap_message(&stderr)) };
            let got = record(&String::from_utf8_lossy(&out.stdout), trap);
            assert_ne!(got, lf(want), "{name} {flag}: the golden did not catch the wrong build");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// The same programs with `--flat-lists` (9.20 S1b, S1d: x86-64 Windows/Linux, macOS AArch64, Linux AArch64 and Linux RISC-V): a `List` of a struct of scalars keeps its rows in the list. Every
/// program must print what the interpreter printed, with and without the optimizer, with the leak check, and the tasks on 1, 2 and 8 threads.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux")), all(target_arch = "riscv64", target_os = "linux")))]
#[test]
fn native_code_with_flat_lists_prints_the_same() {
    for (name, src, want) in PROGRAMS {
        for flags in [vec!["--flat-lists", "--check-leaks", "--verify"], vec!["--flat-lists", "--no-opt", "--check-leaks"], vec!["--flat-lists=scalars", "--check-leaks", "--verify"]] {
            let exe = common::build_exe(name, &lf(src), &flags).unwrap_or_else(|e| panic!("{name} {flags:?}: {e}"));
            for threads in ["1", "2", "8"] {
                let out = common::run_exe_env(&exe, &[], &[("SIQ_THREADS", std::ffi::OsStr::new(threads))]);
                let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
                let trap = if out.status.code() == Some(0) { None } else { Some(common::trap_message(&stderr)) };
                let got = record(&String::from_utf8_lossy(&out.stdout), trap);
                assert_eq!(got, lf(want), "{name} {flags:?} on {threads} threads: status {:?}, stderr {stderr}", out.status.code());
                if want.contains("trap: ") {
                    assert_ne!(out.status.code(), Some(0), "{name} {flags:?}");
                } else {
                    assert_eq!((out.status.code(), stderr.as_str()), (Some(0), ""), "{name} {flags:?}");
                }
            }
            let _ = std::fs::remove_dir_all(exe.parent().unwrap());
        }
    }
}

/// Tasks run on one thread unless there is a pool (`SIQ_THREADS`). On six threads: two that copy one list at the same time, of which the last gives up the texts of the old rows (`fs_unique`),
/// and the cache of freed blocks behind its lock.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn flat_lists_of_tasks_on_several_threads() {
    for name in ["last_owner", "text_tasks", "evict", "taken"] {
        let (_, src, want) = PROGRAMS.iter().find(|p| p.0 == name).unwrap();
        let exe = common::build_exe(name, &lf(src), &["--flat-lists", "--check-leaks"]).unwrap_or_else(|e| panic!("{name}: {e}"));
        for round in 0..4 {
            let out = common::run_exe_env(&exe, &[], &[("SIQ_THREADS", std::ffi::OsStr::new("6"))]);
            let got = (out.status.code(), lf(&String::from_utf8_lossy(&out.stdout)), String::from_utf8_lossy(&out.stderr).into_owned());
            assert_eq!(got, (Some(0), lf(want), String::new()), "{name}, run {round}");
        }
        let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    }
}

/// A program near its heap limit gets back every block that the cache of freed blocks holds, also in a flat build, where the cache has more slots (`runtime.lc_flush`): a hundred freed blocks
/// of 160 KB are in it when one list asks for nearly the whole limit.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn a_full_heap_takes_back_all_blocks_of_the_cache() {
    let src = "struct P {\n    a: Int\n    b: Int\n}\n\nfn many(n: Int) -> Int {\n    var keep: List[List[P]] = []\n    for k in 0..n {\n        var xs: List[P] = List.with_capacity(10000)\n        for j in 0..10000 {\n            xs.push(P { a: k, b: j })\n        }\n        keep.push(xs)\n    }\n    keep.map(|xs| xs[0].a).sum()\n}\n\nfn most(n: Int) -> Res[Int, AllocErr] {\n    let xs: List[P] = List.try_with_capacity(n)?\n    ok(xs.len())\n}\n\nfn main() {\n    print(\"{many(100)}\")\n    match most(1900000) {\n        ok(n) => print(\"{n}\")\n        err(_) => print(\"no memory\")\n    }\n}\n";
    let dir = common::scratch("flat_flush");
    std::fs::write(dir.join("flush.sq"), src).unwrap();
    let o = common::siq_in_env(&dir, &["build", "flush.sq", "--flat-lists", "-o", "flush.exe"], "SIQ_HEAP_LIMIT", "33554432".as_ref());
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    let out = common::run_exe_env(&dir.join("flush.exe"), &[], &[]);
    assert_eq!((out.status.code(), lf(&String::from_utf8_lossy(&out.stdout))), (Some(0), "4950\n0\n".to_string()), "{}", String::from_utf8_lossy(&out.stderr));
}

/// A list of numbers that grows past 16 MiB beside flat lists: Windows gives the pages of the old block back while they are copied (9.793), so such a block must not go into the
/// cache of freed blocks, whose limits are higher in a flat build (`runtime.large_cache`).
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn a_block_whose_pages_went_back_is_not_used_again() {
    let src = "struct P {\n    a: Int\n    b: Int\n}\n\nfn grow(n: Int, k: Int) -> Int {\n    var xs: List[Int] = []\n    for i in 0..n {\n        xs.push(i * k)\n    }\n    var ps: List[P] = []\n    for i in 0..n / 2 {\n        ps.push(P { a: i, b: k })\n    }\n    var t = 0\n    for i in 0..ps.len() {\n        t = (t * 31 + xs[i * 2] + ps[i].a * ps[i].b) % 1000000007\n    }\n    t\n}\n\nfn main() {\n    for k in 1..4 {\n        print(\"{grow(3000000, k)}\")\n    }\n}\n";
    let run = |flags: &[&str]| {
        let exe = common::build_exe("bigblocks", src, flags).unwrap_or_else(|e| panic!("{flags:?}: {e}"));
        let out = common::run_exe(&exe, &[]);
        assert_eq!(out.status.code(), Some(0), "{flags:?}: {}", String::from_utf8_lossy(&out.stderr));
        let _ = std::fs::remove_dir_all(exe.parent().unwrap());
        lf(&String::from_utf8_lossy(&out.stdout))
    };
    assert_eq!(run(&["--flat-lists", "--check-leaks"]), run(&["--no-flat-lists"]));
}

/// An element that is made where a flat list takes it is built out of line, in an area below the frame, when the list is shared or full (`codegen.fused_slow`). The rows have more words
/// than the mask of the texts of a row has bits, and the largest area is larger than what a function may take without touching the pages.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn a_long_row_is_put_into_a_shared_or_full_list() {
    for words in [6usize, 600, 4200] {
        let fields: String = (0..words).map(|i| format!("    f{i}: Int\n")).collect();
        let values: Vec<String> = (0..words).map(|i| format!("f{i}: k + {i}")).collect();
        let (row, last) = (values.join(", "), words - 1);
        let src = format!("struct Row {{\n{fields}}}\n\nfn main() {{\n    var xs: List[Row] = []\n    for k in 0..9 {{\n        xs.push(Row {{ {row} }})\n    }}\n    let old = xs\n    for k in 20..23 {{\n        xs.set(k - 20, Row {{ {row} }})\n    }}\n    var ys: List[Row] = []\n    for i in 0..9 {{\n        ys.push(xs[8 - i])\n    }}\n    var zs = ys\n    for k in 40..43 {{\n        zs.insert(k - 38, Row {{ {row} }})\n    }}\n    print(\"{{zs[1].f{last}}} {{zs[2].f0}} {{zs[3].f{last}}} {{zs[4].f1}} {{zs[5].f{last}}} {{zs[11].f{last}}} {{zs.len()}} {{ys[2].f0}}\")\n    print(\"{{old[1].f{last}}} {{xs[1].f{last}}} {{xs[8].f0}} {{ys[7].f{last}}} {{ys[0].f1}} {{ys.len()}}\")\n}}\n");
        // `ys` is the reversed `xs` (rows of 8 down to 3, then 22, 21, 20); three rows go in from place 2 on.
        let want = format!("{} 40 {} 43 {} {} 12 6\n{} {} 8 {} 9 9\n", words + 6, words + 40, words + 5, words + 19, words, words + 20, words + 20);
        assert_eq!(interp("long", &src, &[]), want, "{words} words");
        for flags in [vec!["--flat-lists", "--check-leaks", "--verify"], vec!["--flat-lists", "--no-opt", "--check-leaks"]] {
            let exe = common::build_exe("long", &src, &flags).unwrap_or_else(|e| panic!("{words} {flags:?}: {e}"));
            // `sub rsp, 32 + 8 * words`: the area is taken for the push, the store and the row that is copied; `sub rsp, 16 + 8 * words` for the row that is inserted.
            if cfg!(target_arch = "x86_64") && words > 6 && flags.len() == 3 && !flags.contains(&"--no-opt") {
                let code = std::fs::read(&exe).unwrap();
                let taken = |size: usize| {
                    let area = [&[0x48, 0x81, 0xEC][..], &(size as u32).to_le_bytes()].concat();
                    code.windows(area.len()).filter(|w| *w == area).count()
                };
                assert_eq!((taken(32 + 8 * words), taken(16 + 8 * words)), (3, 1), "{words}: the areas for a row");
            }
            let out = common::run_exe(&exe, &[]);
            assert_eq!((out.status.code(), lf(&String::from_utf8_lossy(&out.stdout)), String::from_utf8_lossy(&out.stderr).as_ref()), (Some(0), want.clone(), ""), "{words} {flags:?}");
            let _ = std::fs::remove_dir_all(exe.parent().unwrap());
        }
    }
}

/// `!noalloc` counts what a flat layout builds: a whole element read of a list of structs allocates an object with `--flat-lists`, so
/// a function that reads one and is `!noalloc` is refused (`E0511`) there and accepted without the flag (the optimizer leaves no object when
/// the element is only read field by field: `first_x` passes in both, and `mid`, where two elements meet in a variable, since S1c).
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux")), all(target_arch = "riscv64", target_os = "linux")))]
#[test]
fn a_whole_element_read_is_an_allocation_for_noalloc_with_flat_lists() {
    let src = lf(include_str!("flatlist/noalloc.sq"));
    let dir = common::program("noalloc.sq", &src);
    let exe = dir.join(if cfg!(windows) { "p.exe" } else { "p.out" });
    let exe_s = exe.to_string_lossy().into_owned();
    // (With `SIQ_FLAT_LISTS=1` in the environment every build is a flat one, so there is no plain build to look at.)
    // The flat layout is not the default yet (9.20 S1e, `FLAT_BY_DEFAULT` of `build.sq`), and `SIQ_FLAT_LISTS=default` builds as it will be: a program that the flat proof refuses for `!noalloc`
    // is built with boxed elements instead (the layout is not visible to a program, a build error would be). The plain build, `--no-flat-lists` and the default one accept it and print the same line.
    if std::env::var("SIQ_FLAT_LISTS").as_deref() != Ok("1") {
        for (flags, default) in [(vec![], false), (vec!["--no-flat-lists"], false), (vec![], true)] {
            let mut args = vec!["build", "noalloc.sq", "-o", exe_s.as_str()];
            args.extend_from_slice(&flags);
            let plain = if default { common::siq_in_env(&dir, &args, "SIQ_FLAT_LISTS", std::ffi::OsStr::new("default")) } else { common::siq_in(&dir, &args) };
            assert_eq!(plain.status, 0, "{flags:?} default {default}: {}", plain.stderr);
            let out = common::run_exe(&exe, &[]);
            assert_eq!(lf(&String::from_utf8_lossy(&out.stdout)).trim(), "5 6 5 5", "{flags:?} default {default}");
        }
    }
    // A flag wins over the variable: with `SIQ_FLAT_LISTS=1`, `--no-flat-lists` still builds boxed elements, which the proof accepts (it built flat rows before).
    let flags_win = common::siq_in_env(&dir, &["build", "noalloc.sq", "-o", exe_s.as_str(), "--no-flat-lists"], "SIQ_FLAT_LISTS", std::ffi::OsStr::new("1"));
    assert_eq!(flags_win.status, 0, "--no-flat-lists under SIQ_FLAT_LISTS=1: {}", flags_win.stderr);
    // The proof is of the program: with every pass and with none (`--no-opt` keeps the whole `index` of `xs[0].x`, which is not a finding).
    for flags in [vec!["--flat-lists"], vec!["--flat-lists", "--no-opt"]] {
        let mut args = vec!["build", "noalloc.sq", "-o", exe_s.as_str()];
        args.extend_from_slice(&flags);
        let flat = common::siq_in(&dir, &args);
        assert_ne!(flat.status, 0, "{flags:?}: the flat build must refuse it");
        assert!(flat.stderr.contains("E0511") && flat.stderr.contains("whole element"), "{flags:?}: {}", flat.stderr);
        assert!(flat.stderr.contains("in `whole`") && !flat.stderr.contains("in `first_x`") && !flat.stderr.contains("in `mid`") && !flat.stderr.contains("in `reads`"), "{flags:?}: {}", flat.stderr);
    }
    let _ = std::fs::remove_dir_all(&dir);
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
        let script = common::root().join("compiler/tests/wasm_node.mjs");
        return Some(vec!["node".into(), "--no-warnings".into(), script.to_string_lossy().into_owned()]);
    }
    None
}

#[test]
fn wasm_prints_the_same() {
    let Some(cmd) = wasm_runtime() else {
        eprintln!("skipped: no WASI runtime (wasmtime or node)");
        return;
    };
    for (name, src, want) in PROGRAMS {
        let file = format!("{name}.sq");
        let bytes = common::build_target(&file, &lf(src), "wasm", true).expect("it has a main").unwrap_or_else(|e| panic!("{name}: {e:?}"));
        let dir = common::scratch("flatlist-wasm");
        let path = dir.join(format!("{name}.wasm"));
        std::fs::write(&path, &bytes).unwrap();
        let out = Command::new(&cmd[0]).args(&cmd[1..]).arg(&path).output().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        let stdout = lf(&String::from_utf8_lossy(&out.stdout));
        if want.contains("trap: ") {
            assert_eq!(stdout, stdout_of(want), "wasm {name}");
            assert_ne!(out.status.code(), Some(0), "wasm {name} must trap");
        } else {
            assert_eq!(stdout, lf(want), "wasm {name}: {}", String::from_utf8_lossy(&out.stderr));
        }
    }
}

/// `qemu-aarch64` or `qemu-riscv64` (the static user-mode emulators), by name.
fn emulator(names: &[&str]) -> Option<String> {
    names.iter().find(|n| Command::new(n).arg("--version").output().is_ok_and(|o| o.status.success())).map(|n| n.to_string())
}

#[test]
fn arm64_and_riscv64_print_the_same_under_qemu() {
    for (target, names) in [("linux-arm64", ["qemu-aarch64-static", "qemu-aarch64"]), ("linux-riscv64", ["qemu-riscv64-static", "qemu-riscv64"])] {
        let Some(qemu) = emulator(&names) else {
            eprintln!("skipped: no {} on this host", names[1]);
            continue;
        };
        for (name, src, want) in PROGRAMS {
            let file = format!("{name}.sq");
            let dir = common::program(&file, &lf(src));
            let exe = dir.join("run");
            let exe_s = exe.to_string_lossy().into_owned();
            for (mode, flags, boxed_tup) in [
                ("boxed", vec!["--no-flat-lists", "--check-leaks"], false),
                ("flat", vec!["--flat-lists", "--check-leaks", "--verify"], false),
                ("flat-noopt", vec!["--flat-lists", "--no-opt", "--check-leaks"], false),
                ("flat-boxed-tuples", vec!["--flat-lists", "--check-leaks", "--verify"], true),
            ] {
                if boxed_tup && name != "tuples" && name != "pairs" && name != "rows" {
                    continue;
                }
                let mut args = vec!["build", file.as_str(), "--target", target, "-o", exe_s.as_str()];
                args.extend_from_slice(&flags);
                let o = if boxed_tup {
                    common::siq_in_env(&dir, &args, "SIQ_FLAT_TUPLES", std::ffi::OsStr::new("0"))
                } else {
                    common::siq_in(&dir, &args)
                };
                assert_eq!(o.status, 0, "{name} {target} {mode}: {}", o.stderr);
                let ran = common::output_within(Command::new(&qemu).arg(&exe).env("SIQ_THREADS", "1")).unwrap();
                let stderr = String::from_utf8_lossy(&ran.stderr).into_owned();
                let stdout = lf(&common::text(&ran.stdout));
                if want.contains("trap: ") {
                    assert_eq!(stdout, stdout_of(want), "{name} {mode} on {target}");
                    assert_ne!(ran.status.code(), Some(0), "{name} {mode} on {target} must trap");
                } else {
                    assert_eq!((ran.status.code(), stderr.as_str()), (Some(0), ""), "{name} {mode} on {target}");
                    assert_eq!(stdout, lf(want), "{name} {mode} on {target} under {qemu}");
                }
            }
            let _ = std::fs::remove_dir_all(&dir);
        }
    }
}

/// SP.3b (9.20 S1d): `--flat-lists` builds cleanly with `--verify`, `--verify-regs` and `--check-leaks` for
/// `linux-arm64`, `linux-riscv64` and `macos` (producing images distinct from `--no-flat-lists` and enforcing
/// `!noalloc` `E0511` on whole-element reads), while non-flat targets (`wasm`, `freestanding`, `freestanding-riscv64`)
/// stay boxed and produce byte-identical images with or without `--flat-lists`.
#[test]
fn arm64_riscv64_and_macos_flat_lists_cross_build_and_other_targets_stay_boxed() {
    let sample = [
        ("alias", include_str!("flatlist/alias.sq")),
        ("floats", include_str!("flatlist/floats.sq")),
        ("rows", include_str!("flatlist/rows.sq")),
        ("sortmut", include_str!("flatlist/sortmut.sq")),
        ("pops", include_str!("flatlist/pops.sq")),
        ("lcache", include_str!("flatlist/lcache.sq")),
        ("evict", include_str!("flatlist/evict.sq")),
        ("tuples", include_str!("flatlist/tuples.sq")),
        ("texts", include_str!("flatlist/texts.sq")),
        ("rowargs", include_str!("flatlist/rowargs.sq")),
        ("moves", include_str!("flatlist/moves.sq")),
    ];
    for target in ["linux-arm64", "linux-riscv64", "macos"] {
        for (name, src) in sample {
            let file = format!("{name}.sq");
            let dir = common::program(&file, &lf(src));
            let exe = dir.join("out");
            let exe_s = exe.to_string_lossy().into_owned();
            let args = ["build", file.as_str(), "--target", target, "-o", exe_s.as_str(), "--flat-lists", "--verify", "--verify-regs", "--check-leaks"];
            let o = common::siq_in(&dir, &args);
            assert_eq!(o.status, 0, "{name} {target}: {}{}", o.stdout, o.stderr);
            if name == "rows" {
                let flat_bytes = std::fs::read(&exe).unwrap();
                let boxed = dir.join("boxed");
                let boxed_s = boxed.to_string_lossy().into_owned();
                let ob = common::siq_in(&dir, &["build", file.as_str(), "--target", target, "-o", boxed_s.as_str(), "--no-flat-lists", "--check-leaks"]);
                assert_eq!(ob.status, 0, "boxed {name} {target}: {}", ob.stderr);
                let boxed_bytes = std::fs::read(&boxed).unwrap();
                assert_ne!(flat_bytes, boxed_bytes, "{target}: --flat-lists must not be stripped on {name}");
            }
            let _ = std::fs::remove_dir_all(&dir);
        }

        // `!noalloc` refuses a whole-element read under `--flat-lists` and accepts `--no-flat-lists` and `SIQ_FLAT_LISTS=default`.
        let dir = common::program("noalloc.sq", &lf(include_str!("flatlist/noalloc.sq")));
        let exe = dir.join("p");
        let exe_s = exe.to_string_lossy().into_owned();
        let flat = common::siq_in(&dir, &["build", "noalloc.sq", "--target", target, "-o", exe_s.as_str(), "--flat-lists"]);
        assert_ne!(flat.status, 0, "{target}: flat build must refuse noalloc whole-element read");
        assert!(flat.stderr.contains("E0511") && flat.stderr.contains("whole element"), "{target}: {}", flat.stderr);
        let boxed = common::siq_in(&dir, &["build", "noalloc.sq", "--target", target, "-o", exe_s.as_str(), "--no-flat-lists"]);
        assert_eq!(boxed.status, 0, "{target} boxed noalloc: {}", boxed.stderr);
        let def = common::siq_in_env(&dir, &["build", "noalloc.sq", "--target", target, "-o", exe_s.as_str()], "SIQ_FLAT_LISTS", std::ffi::OsStr::new("default"));
        assert_eq!(def.status, 0, "{target} default noalloc: {}", def.stderr);
        let _ = std::fs::remove_dir_all(&dir);
    }

    // Non-flat targets strip `--flat-lists` and emit byte-identical images.
    let tiny = "struct P {\n    x: Int\n    y: Int\n}\n\nfn main() {\n    var xs: List[P] = [P { x: 1, y: 2 }]\n    xs.push(P { x: 3, y: 4 })\n    print(\"{xs[0].x + xs[1].y}\")\n}\n";
    for target in ["wasm", "freestanding", "freestanding-riscv64"] {
        let dir = common::program("tiny.sq", tiny);
        let b = dir.join("boxed");
        let f = dir.join("flat");
        let ob = common::siq_in(&dir, &["build", "tiny.sq", "--target", target, "-o", &b.to_string_lossy(), "--no-flat-lists"]);
        assert_eq!(ob.status, 0, "{target} boxed: {}", ob.stderr);
        let of = common::siq_in(&dir, &["build", "tiny.sq", "--target", target, "-o", &f.to_string_lossy(), "--flat-lists"]);
        assert_eq!(of.status, 0, "{target} flat: {}", of.stderr);
        assert_eq!(std::fs::read(&b).unwrap(), std::fs::read(&f).unwrap(), "{target}: must stay boxed and byte-identical with --flat-lists");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// SP.3 M2: flat tuples (`--flat-lists` / `--opt=all,flat,flattup`) match the golden output
/// with `--verify`, `--verify-regs`, and `--check-leaks`, and the deliberate wrong build (`ftmut`)
/// is refused without `SIQ_ALLOW_VEC_MUTANT=1` and caught by the golden when allowed.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux")), all(target_arch = "riscv64", target_os = "linux")))]
#[test]
fn flat_tuples_golden_and_mutant() {
    let src = lf(include_str!("flatlist/tuples.sq"));
    let want = lf(include_str!("flatlist/tuples.out"));
    let dir = common::program("tuples.sq", &src);
    let exe = dir.join(if cfg!(windows) { "t.exe" } else { "t.out" });
    let exe_s = exe.to_string_lossy().into_owned();
    // `--flat-lists` is both layouts; `SIQ_FLAT_TUPLES=0` leaves the tuples out: the same lines from another program.
    let args = ["build", "tuples.sq", "-o", &exe_s, "--flat-lists", "--verify", "--verify-regs", "--check-leaks"];
    let mut images = vec![];
    for tuples in ["", "0"] {
        let o = common::siq_in_env(&dir, &args, "SIQ_FLAT_TUPLES", std::ffi::OsStr::new(tuples));
        assert_eq!(o.status, 0, "flat tuples {tuples:?} build: {}{}", o.stdout, o.stderr);
        let out = common::run_exe(&exe, &[]);
        assert_eq!((out.status.code(), String::from_utf8_lossy(&out.stderr).as_ref()), (Some(0), ""), "{tuples:?}");
        assert_eq!(lf(&String::from_utf8_lossy(&out.stdout)), want, "{tuples:?}");
        images.push(std::fs::read(&exe).unwrap());
    }
    assert_ne!(images[0], images[1], "`--flat-lists` alone must lay out the tuples too");

    let mexe = dir.join(if cfg!(windows) { "m.exe" } else { "m.out" });
    let mexe_s = mexe.to_string_lossy().into_owned();
    let margs = ["build", "tuples.sq", "-o", &mexe_s, "--flat-lists", "--opt=all,flat,flattup,ftmut"];
    let refused = common::siq_in(&dir, &margs);
    assert_ne!(refused.status, 0, "ftmut must be refused without SIQ_ALLOW_VEC_MUTANT=1");
    let mo = common::siq_in_env(&dir, &margs, "SIQ_ALLOW_VEC_MUTANT", std::ffi::OsStr::new("1"));
    assert_eq!(mo.status, 0, "ftmut build: {}{}", mo.stdout, mo.stderr);
    let mout = common::run_exe(&mexe, &[]);
    let mstderr = String::from_utf8_lossy(&mout.stderr).into_owned();
    let mtrap = if mout.status.code() == Some(0) { None } else { Some(common::trap_message(&mstderr)) };
    let mgot = record(&String::from_utf8_lossy(&mout.stdout), mtrap);
    assert_ne!(mgot, want, "ftmut must diverge from the golden output");
    let _ = std::fs::remove_dir_all(&dir);
}
