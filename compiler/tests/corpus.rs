//! The corpus of verified programs (`corpus/`, 6.2b) and the `llms.txt` that points at it.
//!
//! Every program is a file that begins with header lines, `//! task:` (what it does, one line), then what `siq`
//! must do with it: `//! run: ARGS` and the `//! out: LINE` lines of the output it prints, once per case, or
//! `//! test: NAME` for each `test` or `prop` that must pass, or nothing for a program that only has to check. The
//! rest is the program as `siq fmt` writes it. The files come from three places and are written by this test with
//! `SIQ_BLESS=1 cargo test --release --test corpus`; without it the test compares what is on disk with what the
//! sources give now, so the corpus cannot go stale:
//!
//! - `tasks/`: the 100 reference solutions of `bench/gen` with the task and up to three of its cases;
//! - `examples/`: the programs of `examples/` that run or test deterministically;
//! - `library/`: programs of `compiler/tests/lib` that show the library and the language, with the output the
//!   compiler of record gives (the test suite already holds native code to it).
//!
//! Then every program is compiled and run, and its output compared. The corpus is deterministic (sorted, no dates)
//! and small (`MAX_BYTES`).
mod common;

use std::path::{Path, PathBuf};

/// The corpus may not grow beyond this many bytes of programs (it ships with the language).
const MAX_BYTES: usize = 400_000;

/// What a program has to do.
enum Expect {
    /// Run with these arguments and print these lines, case by case (from `bench/gen`'s `cases.txt`).
    Cases(Vec<(Vec<String>, Vec<String>)>),
    /// Run without arguments; the output is the file next to the source, or what the interpreter prints.
    Run(Option<PathBuf>),
    /// Pass every `test` and `prop` of the file.
    Tests,
    /// Only check.
    Check,
}

struct Entry {
    group: &'static str,
    id: String,
    title: String,
    src: PathBuf,
    expect: Expect,
}

fn root() -> PathBuf {
    common::root()
}

fn read(p: &Path) -> String {
    std::fs::read_to_string(p).unwrap_or_else(|e| panic!("{}: {e}", p.display())).replace("\r\n", "\n")
}

/// The one-line task of a benchmark task: the last paragraph of `task.md`.
fn task_line(id: &str) -> String {
    let text = read(&root().join("bench/gen/tasks").join(id).join("task.md"));
    let para = text.trim().rsplit("\n\n").next().unwrap().trim();
    para.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Up to three of the cases of a task: the first, one in the middle and the last.
fn cases_of(id: &str) -> Vec<(Vec<String>, Vec<String>)> {
    let text = read(&root().join("bench/gen/tasks").join(id).join("cases.txt"));
    let all: Vec<(Vec<String>, Vec<String>)> = text
        .lines()
        .filter(|l| l.contains("=>"))
        .map(|l| {
            let (args, out) = l.split_once("=>").unwrap();
            let out = out.strip_prefix(' ').unwrap_or(out);
            (args.split_whitespace().map(str::to_string).collect(), vec![out.to_string()])
        })
        .collect();
    let mut picked = vec![];
    for i in [0, all.len() / 2, all.len() - 1] {
        if !picked.contains(&i) {
            picked.push(i);
        }
    }
    picked.into_iter().map(|i| all[i].clone()).collect()
}

/// The programs of `compiler/tests/lib` the corpus takes: a good example of the library or the language that
/// finishes fast and prints the same on every host (no network, no clock, nothing that varies).
const LIBRARY: &[(&str, &str)] = &[
    ("bytes", "Build, index, slice, compare and convert `Bytes` and text."),
    ("buf", "Packed buffers `Buf[T]` of numbers changed in place."),
    ("buf_simd", "SIMD on `Buf[T]`: sixteen bytes loaded as a `U8x16` and stored back."),
    ("closures_over_lists", "Closures over lists with `map` and `filter`."),
    ("destructuring", "Destructure tuples and structs in `let`, `for` and closure parameters."),
    ("effect_fakes", "Replace the clock and the file system in a test with `with time=... { }` and `with fs=... { }`."),
    ("effect_fakes_net", "Replace the network in a test with `with net=net.fake(routes) { }`."),
    ("effect_fakes_time", "Replace the clock in a test."),
    ("enum_strings", "Enums that show as text."),
    ("hash_maps", "Maps with text, integer and tuple keys, counting and updating."),
    ("list_basics", "Basic `List` methods: push, pop, insert, remove, sort, reverse."),
    ("list_of_structs", "A list of structs, sorted and searched."),
    ("lists_of_strings", "Lists of text: split, join, sort and concatenate."),
    ("map_counts", "Count items with a `Map` and `m[k] += 1`."),
    ("nested_lists", "Lists of lists."),
    ("opt_res_text", "`Opt` and `Res` values, `?` and their text."),
    ("ordering", "`<`, `sort`, `min`, `max` and the order of `Map` and `Set` keys on tuples, structs, enums and lists."),
    ("pair_returns", "Functions that return tuples and the `(a, b) = ...` assignment."),
    ("permutations", "Generate permutations recursively."),
    ("python_operators", "Operators that behave as in Python: `//`-free integer division, `**`, repeating text and lists."),
    ("reflection", "`type_info[T]` and `comptime for` over the fields and variants of a type."),
    ("set_dedupe", "Remove duplicates with a `Set`."),
    ("simd", "SIMD vectors: every operation of every vector type."),
    ("simd_find", "`Str.find`, `contains`, `split` and `replace` over long text."),
    ("simd_sums", "Sums of lists of integers."),
    ("sort_map_set", "Sort lists and iterate `Map` and `Set` in key order."),
    ("std_formats", "The pure library modules: base64, hash, csv, date, regex, cli."),
    ("str_ops", "Text methods: upper, lower, trim, split, replace, find, starts_with."),
    ("str_slice_chars", "Slice text by characters."),
    ("string_building", "Build text with interpolation and `join`."),
    ("struct_with_lists", "A struct that holds lists, changed through a `mut` parameter."),
    ("task_channels", "Tasks that talk over channels."),
    ("task_scope", "A scope that spawns tasks and joins them."),
    ("template", "`std.template`: values, paths, loops, conditions and comments."),
    ("underscore_closures", "`_` in a call argument makes a closure: `xs.map(_ * 2)`."),
    ("with_scope", "`with value { }` runs the value's `exit` on every way out of the block."),
    ("wrapping", "Wrapping arithmetic: `wrap_add`, `wrap_sub`, `wrap_mul` and what overflow does."),
];

/// The programs of `examples/` the corpus takes: (file, title, what it must do).
fn example_entries() -> Vec<Entry> {
    let dir = root().join("examples");
    let table: [(&str, &str, Expect); 5] = [
        ("hello", "Print a greeting.", Expect::Run(None)),
        ("shapes", "Enums, traits, generics and tests: shapes and their areas.", Expect::Tests),
        ("users", "Read and write JSON users with `@derive(Json)` and handle `Res` errors.", Expect::Tests),
        ("http_server", "An HTTP server with routes, query parameters and JSON bodies, tested without a network.", Expect::Tests),
        ("concurrency", "Fetch many URLs at once with tasks inside a scope.", Expect::Check),
    ];
    table.into_iter().map(|(id, title, expect)| Entry { group: "examples", id: id.to_string(), title: title.to_string(), src: dir.join(format!("{id}.sq")), expect }).collect()
}

fn entries() -> Vec<Entry> {
    let mut all = vec![];
    let dir = root().join("bench/gen/reference/siqod");
    let mut refs: Vec<PathBuf> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().path()).filter(|p| p.extension().is_some_and(|x| x == "sq")).collect();
    refs.sort();
    for p in refs {
        let id = p.file_stem().unwrap().to_string_lossy().to_string();
        let title = task_line(&id);
        let expect = Expect::Cases(cases_of(&id));
        all.push(Entry { group: "tasks", id, title, src: p, expect });
    }
    all.extend(example_entries());
    for (name, title) in LIBRARY {
        let src = root().join("compiler/tests/lib").join(format!("{name}.sq"));
        let out = src.with_extension("out");
        all.push(Entry { group: "library", id: name.to_string(), title: title.to_string(), src, expect: Expect::Run(if out.exists() { Some(out) } else { None }) });
    }
    all
}

/// The source as `siq fmt` writes it.
fn formatted(e: &Entry) -> String {
    let dir = common::scratch("corpus-fmt");
    std::fs::write(dir.join("p.sq"), read(&e.src)).unwrap();
    let o = common::siq_in(&dir, &["fmt", "p.sq"]);
    assert_eq!(o.status, 0, "{}: siq fmt: {}{}", e.src.display(), o.stdout, o.stderr);
    let text = read(&dir.join("p.sq"));
    let _ = std::fs::remove_dir_all(&dir);
    text
}

/// Run the program (as `p.sq`) with arguments: its output lines, or the failure.
fn run_lines(src: &str, args: &[String]) -> Result<Vec<String>, String> {
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let out = common::interp_named("p.sq", src, &args, &[])?;
    Ok(out.lines().map(str::to_string).collect())
}

/// The corpus file for an entry: header lines, then the formatted program. `outputs` are the lines of each case.
fn render(e: &Entry, body: &str, run: &[(Vec<String>, Vec<String>)], tests: &[String]) -> String {
    let mut s = format!("//! task: {}\n", e.title);
    for (args, out) in run {
        s.push_str(&format!("//! run: {}\n", args.join(" ")).replace("run: \n", "run:\n"));
        for l in out {
            s.push_str(&format!("//! out: {l}\n").replace("out: \n", "out:\n"));
        }
    }
    for t in tests {
        s.push_str(&format!("//! test: {t}\n"));
    }
    s.push_str(body);
    s
}

/// What the sources give now for an entry: the text of its corpus file.
fn build(e: &Entry) -> String {
    let body = formatted(e);
    match &e.expect {
        Expect::Cases(cases) => render(e, &body, cases, &[]),
        Expect::Run(file) => {
            let out: Vec<String> = match file {
                Some(f) => read(f).lines().map(str::to_string).collect(),
                None => run_lines(&body, &[]).unwrap_or_else(|m| panic!("{}: {m}", e.src.display())),
            };
            render(e, &body, &[(vec![], out)], &[])
        }
        Expect::Tests => {
            let names: Vec<String> = common::tests(&body).into_iter().map(|t| t.name).collect();
            render(e, &body, &[], &names)
        }
        Expect::Check => render(e, &body, &[], &[]),
    }
}

fn corpus_dir() -> PathBuf {
    root().join("corpus")
}

fn file_of(e: &Entry) -> PathBuf {
    corpus_dir().join(e.group).join(format!("{}.sq", e.id))
}

/// `corpus/INDEX.md`: one line per program.
fn index_text(all: &[Entry]) -> String {
    let mut s = String::from("# Corpus of verified programs\n\nEvery program is compiled and run by the test suite (`compiler/tests/corpus.rs`) and prints what its header says. A header is `//! task:` (what it does), then `//! run: ARGS` with the `//! out:` lines it prints (each case), or `//! test: NAME` for each test that passes. Written by `SIQ_BLESS=1 cargo test --release --test corpus`.\n");
    for g in ["tasks", "examples", "library"] {
        s.push_str(&format!("\n## {g}\n\n"));
        for e in all.iter().filter(|e| e.group == g) {
            s.push_str(&format!("- [{}]({}/{}.sq): {}\n", e.id, e.group, e.id, e.title));
        }
    }
    s
}

/// `llms.txt` at the root of the repository.
fn llms_text(all: &[Entry]) -> String {
    let n = |g: &str| all.iter().filter(|e| e.group == g).count();
    let mut topics: Vec<String> = std::fs::read_dir(root().join("spec/topics")).unwrap().map(|e| e.unwrap().path().file_stem().unwrap().to_string_lossy().to_string()).collect();
    topics.sort();
    let pin = common::pin_line();
    let mut s = format!(
        "# Siqod\n\n{pin}\n\n> Siqod is a statically typed systems language that models write: no null, no exceptions, no implicit conversions, effects in signatures, and a compiler that gives every error a stable code and, where possible, a machine-applicable fix. One binary (`siq`) is compiler, linker, formatter, test runner, language server and tool server for agents.\n\nWrite Siqod from the core below; fetch a topic sheet only when the task needs it. Check every program with `siq check --json FILE` and apply `siq fix`.\n\n## Language reference, in layers\n\n- [Core](spec/core.md): the language in about 1,500 tokens; `siq topic` prints it\n- [Full reference](spec/siqod.llms.md): everything in one document; `siq topic full`\n",
    );
    for t in &topics {
        s.push_str(&format!("- [Topic: {t}](spec/topics/{t}.md): `siq topic {t}`\n"));
    }
    s.push_str(&format!(
        "\n## Library\n\n- `siq api std.NAME` prints the public API of a library module (signatures and docs, no bodies); the modules are named in the core\n- `siq ctx FILE SYMBOL` the minimum context to use one symbol; `siq query type FILE:LINE:COL`; `siq query callers FILE FN` (the whole package)\n\n## Verified programs\n\n- [Corpus index](corpus/INDEX.md): {} programs, each compiled and run by the test suite with its expected output in its header\n- [Tasks](corpus/tasks/): {} solutions of benchmark tasks, with the task line and cases\n- [Examples](corpus/examples/): {} programs of the repository's `examples/`\n- [Library](corpus/library/): {} programs showing the library and the language\n\n## Tools for agents\n\n- `siq check --json FILE` (or `--brief`): every diagnostic with a stable code, exact span and patch; `siq fix` applies the safe patches; `siq explain CODE`\n- `siq run FILE -- ARGS`, `siq test FILE`, `siq fmt FILE`, `siq build FILE --target ...`\n- `siq mcp`: the same as a Model Context Protocol server over standard input and output (or HTTP: `--http PORT`); the topic sheets and the corpus are its resources\n\n## Optional\n\n- [Language design](docs/design.md)\n- [Token economy](docs/token-economy.md)\n",
        all.len(),
        n("tasks"),
        n("examples"),
        n("library")
    ));
    s
}

fn bless() -> bool {
    std::env::var("SIQ_BLESS").is_ok_and(|v| !v.is_empty() && v != "0")
}

/// The files of the corpus on disk, as paths relative to `corpus/`, sorted.
fn on_disk() -> Vec<String> {
    let mut out = vec![];
    for g in ["tasks", "examples", "library"] {
        let Ok(rd) = std::fs::read_dir(corpus_dir().join(g)) else { continue };
        for e in rd {
            out.push(format!("{g}/{}", e.unwrap().file_name().to_string_lossy()));
        }
    }
    out.sort();
    out
}

/// What `corpus/` and `llms.txt` have to be: the programs, the text of each, `INDEX.md` and `llms.txt`.
fn given() -> (Vec<Entry>, Vec<String>, String, String) {
    let all = entries();
    let built = common::parallel(&all, build);
    let mut bytes = 0;
    for b in &built {
        bytes += b.len();
    }
    assert!(bytes <= MAX_BYTES, "the corpus has grown to {bytes} bytes (limit {MAX_BYTES}): drop programs from the `LIBRARY` table");
    let index = index_text(&all);
    let llms = llms_text(&all);
    (all, built, index, llms)
}

/// Under `SIQ_BLESS` writes the corpus, once for the tests of this file, which run side by side: each calls it before it reads `corpus/`, so none
/// reads files that another is writing. Whether it is `SIQ_BLESS`.
fn blessed() -> bool {
    static WRITTEN: std::sync::OnceLock<()> = std::sync::OnceLock::new();
    if !bless() {
        return false;
    }
    WRITTEN.get_or_init(|| {
        let (all, built, index, llms) = given();
        let _ = std::fs::remove_dir_all(corpus_dir().join("tasks"));
        let _ = std::fs::remove_dir_all(corpus_dir().join("examples"));
        let _ = std::fs::remove_dir_all(corpus_dir().join("library"));
        for (e, text) in all.iter().zip(&built) {
            let f = file_of(e);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(&f, text).unwrap();
        }
        std::fs::write(corpus_dir().join("INDEX.md"), &index).unwrap();
        std::fs::write(root().join("llms.txt"), &llms).unwrap();
    });
    true
}

#[test]
fn the_corpus_is_what_the_sources_give() {
    if blessed() {
        return;
    }
    let (all, built, index, llms) = given();
    let want_files: Vec<String> = {
        let mut v: Vec<String> = all.iter().map(|e| format!("{}/{}.sq", e.group, e.id)).collect();
        v.sort();
        v
    };
    assert_eq!(on_disk(), want_files, "the files of corpus/ are not the programs the sources name; run `SIQ_BLESS=1 cargo test --release --test corpus`");
    for (e, text) in all.iter().zip(&built) {
        assert!(read(&file_of(e)) == *text, "corpus/{}/{}.sq is not what {} gives now; run `SIQ_BLESS=1 cargo test --release --test corpus`", e.group, e.id, e.src.display());
    }
    assert!(read(&corpus_dir().join("INDEX.md")) == index, "corpus/INDEX.md is stale; run `SIQ_BLESS=1 cargo test --release --test corpus`");
    assert!(read(&root().join("llms.txt")) == llms, "llms.txt is stale; run `SIQ_BLESS=1 cargo test --release --test corpus`");
}

/// A corpus file's header: the task, the cases (arguments and output lines) and the tests that must pass.
struct Header {
    task: String,
    cases: Vec<(Vec<String>, Vec<String>)>,
    tests: Vec<String>,
}

fn header_of(text: &str) -> Header {
    let mut h = Header { task: String::new(), cases: vec![], tests: vec![] };
    for l in text.lines() {
        let Some(rest) = l.strip_prefix("//! ") else {
            if l == "//!" {
                continue;
            }
            break;
        };
        if let Some(t) = rest.strip_prefix("task: ") {
            h.task = t.to_string();
        } else if let Some(a) = rest.strip_prefix("run:") {
            h.cases.push((a.split_whitespace().map(str::to_string).collect(), vec![]));
        } else if let Some(o) = rest.strip_prefix("out:") {
            h.cases.last_mut().expect("`out:` before `run:`").1.push(o.strip_prefix(' ').unwrap_or(o).to_string());
        } else if let Some(t) = rest.strip_prefix("test: ") {
            h.tests.push(t.to_string());
        } else {
            panic!("unknown header line `{l}`");
        }
    }
    h
}

/// Every program of the corpus compiles, runs and prints what its header says.
#[test]
fn every_corpus_program_compiles_and_prints_its_expected_output() {
    blessed();
    let mut files = vec![];
    for g in ["tasks", "examples", "library"] {
        let mut v: Vec<PathBuf> = std::fs::read_dir(corpus_dir().join(g)).unwrap().map(|e| e.unwrap().path()).collect();
        v.sort();
        files.extend(v);
    }
    assert!(files.len() >= 140, "only {} programs in the corpus", files.len());
    let failures: Vec<String> = common::parallel(&files, |f| {
        let text = read(f);
        let name = f.strip_prefix(corpus_dir()).unwrap().to_string_lossy().replace('\\', "/");
        let h = header_of(&text);
        if h.task.is_empty() {
            return Some(format!("{name}: no `//! task:` line"));
        }
        let (ok, diags) = common::check(&text);
        if !ok || diags.trim() != "ok" {
            return Some(format!("{name}: does not check:\n{diags}"));
        }
        for (args, want) in &h.cases {
            match run_lines(&text, args) {
                Ok(got) if got == *want => {}
                Ok(got) => return Some(format!("{name}: `run: {}` printed {got:?}, the header says {want:?}", args.join(" "))),
                Err(m) => return Some(format!("{name}: `run: {}` failed: {m}", args.join(" "))),
            }
        }
        if !h.tests.is_empty() {
            let got = common::tests(&text);
            let names: Vec<&str> = got.iter().map(|t| t.name.as_str()).collect();
            let want: Vec<&str> = h.tests.iter().map(String::as_str).collect();
            if names != want || got.iter().any(|t| !t.ok) {
                return Some(format!("{name}: tests {names:?} (ok: {:?}), the header says {want:?}", got.iter().map(|t| t.ok).collect::<Vec<_>>()));
            }
        }
        None
    })
    .into_iter()
    .flatten()
    .collect();
    assert!(failures.is_empty(), "{} corpus programs fail:\n{}", failures.len(), failures.join("\n"));
}
