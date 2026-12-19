//! Fuzzing (6.3c): mutated inputs, deterministic from a seed, for the compiler's front end (`siq check`, `siq fmt`) and for
//! the library parsers (JSON, URL, DEFLATE/gzip/zlib, regex, template, PNG, the `.sqa` asset container, CSV, base64, dates, PEM and X.509). The rule:
//! no input may crash the program that reads it, trap, or hang, and the inverses of the parsers must hold (what
//! `json.print` writes parses back, what `compress.gzip` writes is read back, what `fmt` writes is stable).
//!
//! 6.3c3 adds: the typed decode of `std.json` (`json_typed`), the readers of HTTP requests and responses and a server's
//! loop over a connection (`http_req`, `http_resp`, `http_serve`: the driver makes a pair of connected sockets on the
//! loopback, writes the input on one and gives the other to the reader, through hooks appended to a copy of `http.sq`), the
//! records and handshake messages of TLS (`tls`: two sans-IO sessions with fixed secrets, the input replacing what one
//! sends, sealed with the real keys where the protocol encrypts it; hooks appended to a copy of `tls.sq`), an X.509 chain
//! damaged one element at a time (`chain`, with the structure-aware mutator of `fuzz/der.rs`), a PEM key given to
//! `tls.identity` (`pemkey`), and, in `fuzz/process.rs`, the language server's input (framing and JSON-RPC bodies, over
//! mutated programs too) and the manifest and lock readers, which are reached through the `siq` command.
//!
//! The compiler is fed files in batches (`check` of many files in one process; a batch that fails is run again file by
//! file to name the culprit); the library parsers are run by one program, `fuzz/lib.sq`, built natively once and given a
//! directory of inputs. Findings are kept in `compiler/target/fuzz-failures/`; a case worth keeping goes into
//! `compiler/tests/fuzz/corpus/KIND/` and is replayed on every run, first.
//!
//! `SIQ_FUZZ_ITERS=N` is how many mutated inputs each kind gets (default 120), `SIQ_FUZZ_SEED=S` the seed (default 1).
//! `SIQ_FUZZ_BIG=1` adds the stress inputs of 20,000 levels (6.3c1 is fixed: E0114; 6.3c2, the time, is too: `quadratic.rs` keeps
//! the bounds, and `fmt` is run on every stress input).
//! Everything is bounded: a process that runs longer than its limit is killed and reported as a hang.
#![allow(dead_code)]

mod common;
#[path = "fuzz/der.rs"]
mod der;
mod progen;
#[path = "fuzz/process.rs"]
mod process;

use common::{Out, TIMED_OUT, parallel, run_limited, scratch, siq};
use progen::Rng;
use std::path::{Path, PathBuf};
use std::process::Command;

fn env_num(name: &str, default: u64) -> u64 {
    std::env::var(name).ok().and_then(|v| v.parse().ok()).unwrap_or(default)
}

fn tests_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests")
}

fn failures_dir(kind: &str) -> PathBuf {
    let d = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/fuzz-failures").join(kind);
    let _ = std::fs::create_dir_all(&d);
    d
}

fn files_in(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = match std::fs::read_dir(dir) {
        Ok(rd) => rd.map(|e| e.unwrap().path()).filter(|p| p.is_file()).collect(),
        Err(_) => vec![],
    };
    v.sort();
    v
}

// ---------------------------------------------------------------------------------------------- mutations

const INTERESTING: [u8; 14] = [0, 1, 0x7f, 0x80, 0xff, b'"', b'\\', b'{', b'}', b'[', b']', b'(', b')', b'\n'];

/// `seed` with a few random changes: bit flips, bytes, inserted and removed ranges, repeated ranges, tokens of the kind's
/// dictionary, a splice with another seed, a cut.
fn mutate(rng: &mut Rng, seed: &[u8], pool: &[Vec<u8>], dict: &[&str]) -> Vec<u8> {
    let mut v = seed.to_vec();
    for _ in 0..1 + rng.below(4) {
        let n = v.len();
        match rng.below(11) {
            0 if n > 0 => {
                let i = rng.below(n as u64) as usize;
                v[i] ^= 1 << rng.below(8);
            }
            1 if n > 0 => {
                let i = rng.below(n as u64) as usize;
                v[i] = if rng.chance(1, 2) { *rng.pick(&INTERESTING) } else { rng.below(256) as u8 };
            }
            2 => {
                let at = rng.below(n as u64 + 1) as usize;
                for _ in 0..1 + rng.below(8) {
                    v.insert(at, rng.below(256) as u8);
                }
            }
            3 if n > 0 => {
                let a = rng.below(n as u64) as usize;
                let b = (a + 1 + rng.below(16) as usize).min(n);
                v.drain(a..b);
            }
            4 if n > 0 => {
                let a = rng.below(n as u64) as usize;
                let b = (a + 1 + rng.below(32) as usize).min(n);
                let piece = v[a..b].to_vec();
                let at = rng.below(n as u64 + 1) as usize;
                for (k, byte) in piece.into_iter().enumerate() {
                    v.insert(at + k, byte);
                }
            }
            5 | 6 if !dict.is_empty() => {
                let tok = rng.pick(dict).as_bytes().to_vec();
                let at = rng.below(n as u64 + 1) as usize;
                if rng.chance(1, 3) && n > 0 {
                    let end = (at + tok.len()).min(n);
                    v.splice(at.min(end)..end, tok);
                } else {
                    for (k, byte) in tok.into_iter().enumerate() {
                        v.insert(at + k, byte);
                    }
                }
            }
            7 if n > 0 => {
                let cut = rng.below(n as u64) as usize;
                v.truncate(cut);
            }
            8 if !pool.is_empty() => {
                let other = rng.pick(pool);
                let a = rng.below(n as u64 + 1) as usize;
                let b = rng.below(other.len() as u64 + 1) as usize;
                v.truncate(a);
                v.extend_from_slice(&other[b..]);
            }
            9 if n > 0 => {
                // a range repeated many times: nesting and length bombs
                let a = rng.below(n as u64) as usize;
                let b = (a + 1 + rng.below(6) as usize).min(n);
                let piece = v[a..b].to_vec();
                let times = 2 + rng.below(300) as usize;
                let mut out = v[..a].to_vec();
                for _ in 0..times {
                    out.extend_from_slice(&piece);
                }
                out.extend_from_slice(&v[b..]);
                v = out;
            }
            _ => {
                let at = rng.below(n as u64 + 1) as usize;
                v.insert(at, *rng.pick(&INTERESTING));
            }
        }
        v.truncate(1 << 16);
    }
    v
}

// ------------------------------------------------------------------------------------------ compiler front end

/// Programs of the repository to start from: small ones, spread over the examples and the test programs.
fn program_seeds() -> Vec<Vec<u8>> {
    let mut files = vec![];
    for dir in ["../examples", "tests/lib", "tests/heap", "tests/opt", "tests/opt_traps", "tests/comptime"] {
        files.extend(files_in(&Path::new(env!("CARGO_MANIFEST_DIR")).join(dir)).into_iter().filter(|p| p.extension().is_some_and(|e| e == "sq")));
    }
    let mut seeds: Vec<Vec<u8>> = files.iter().map(|p| std::fs::read(p).unwrap()).filter(|b| b.len() < 6000).collect();
    seeds.sort();
    seeds
}

const SQ_DICT: [&str; 40] = [
    "fn ", "let ", "var ", "match ", "if ", "else ", "for ", "in ", "while ", "loop ", "return ", "break", "continue", "struct ", "enum ", "impl ", "trait ", "use std.", "@derive(", "comptime ", "unsafe {", "extern \"c\" {", "->", "=>", "..", "..=", "|x|", "{", "}", "(", ")", "[", "]", "\"{", "'", "//", "///", "\n", "_", "asm(\"",
];

/// Inputs that stress the parser rather than corrupt a program: deep nesting, long lines, odd bytes.
fn stress_inputs() -> Vec<(String, Vec<u8>)> {
    let rep = |s: &str, n: usize| s.repeat(n);
    let mut v: Vec<(String, Vec<u8>)> = vec![];
    let big = std::env::var_os("SIQ_FUZZ_BIG").is_some_and(|v| !v.is_empty());
    let sizes: &[usize] = if big { &[200, 2000, 20000] } else { &[100, 400, 2000] };
    for &n in sizes {
        v.push((format!("parens{n}"), format!("fn main(){{\nlet x={}1{}\n}}\n", rep("(", n), rep(")", n)).into_bytes()));
        v.push((format!("brackets{n}"), format!("fn main(){{\nlet x={}{}\n}}\n", rep("[", n), rep("]", n)).into_bytes()));
        v.push((format!("blocks{n}"), format!("fn main(){{\n{}{}\n}}\n", rep("{", n), rep("}", n)).into_bytes()));
        v.push((format!("ifs{n}"), format!("fn main(){{\n{}1{}\n}}\n", rep("if true{", n), rep("}else{2}", n)).into_bytes()));
        v.push((format!("closures{n}"), format!("fn main(){{\nlet f={}1\n}}\n", rep("|x|", n)).into_bytes()));
        v.push((format!("negs{n}"), format!("fn main(){{\nlet x={}1\n}}\n", rep("-", n)).into_bytes()));
        v.push((format!("nots{n}"), format!("fn main(){{\nlet x={}true\n}}\n", rep("not ", n)).into_bytes()));
        v.push((format!("sum{n}"), format!("fn main(){{\nlet x=1{}\n}}\n", rep("+1", n)).into_bytes()));
        v.push((format!("calls{n}"), format!("fn main(){{\nlet x=f{}\n}}\n", rep("(f", n) + &rep(")", n)).into_bytes()));
        v.push((format!("methods{n}"), format!("fn main(){{\nlet x=a{}\n}}\n", rep(".b()", n)).into_bytes()));
        v.push((format!("interp{n}"), format!("fn main(){{\nlet x={}x{}\n}}\n", rep("\"{", n), rep("}\"", n)).into_bytes()));
        v.push((format!("lines{n}"), rep("\n", n * 10).into_bytes()));
        v.push((format!("string{n}"), format!("fn main(){{\nlet x=\"{}\"\n}}\n", rep("a", n * 10)).into_bytes()));
        v.push((format!("ident{n}"), format!("fn main(){{\nlet {}=1\n}}\n", rep("a", n * 10)).into_bytes()));
        v.push((format!("tuple{n}"), format!("fn main(){{\nlet x=({})\n}}\n", rep("1,", n)).into_bytes()));
        v.push((format!("fns{n}"), rep("fn f(){\n}\n", n).into_bytes()));
        v.push((format!("match{n}"), format!("fn main(){{\nmatch 1{{\n{}}}\n}}\n", rep("1=>1\n", n)).into_bytes()));
        // Long inputs of a program's own kind: distinct arms, a long list, a long block (6.3c2: all linear now).
        let arms: String = (0..n).map(|i| format!("{i}=>{i}\n")).collect();
        v.push((format!("arms{n}"), format!("fn f(a:Int)->Int{{\nmatch a{{\n{arms}_=>0\n}}\n}}\n").into_bytes()));
        let items: Vec<String> = (0..n).map(|i| i.to_string()).collect();
        v.push((format!("list{n}"), format!("fn main(){{\nlet x=[{}]\n}}\n", items.join(",")).into_bytes()));
        let lets: String = (0..n).map(|i| format!("let a{i}={i}\n")).collect();
        v.push((format!("lets{n}"), format!("fn main(){{\n{lets}}}\n").into_bytes()));
    }
    v.push(("empty".into(), vec![]));
    v.push(("nul".into(), vec![0, 0, 0]));
    v.push(("nul_in_text".into(), b"fn main(){\nlet x=\"a\0b\"\n}\n".to_vec()));
    v.push(("bad_utf8".into(), vec![0xff, 0xfe, b'f', b'n', 0xc0, 0x80, 0xed, 0xa0, 0x80]));
    v.push(("bom".into(), b"\xef\xbb\xbffn main(){\n}\n".to_vec()));
    v.push(("crlf".into(), b"fn main(){\r\nlet x=1\r\nprint(x)\r\n}\r\n".to_vec()));
    v.push(("cr".into(), b"fn main(){\rlet x=1\r}\r".to_vec()));
    v.push(("only_comment".into(), b"// ".to_vec()));
    v.push(("unterminated_block".into(), b"fn main(){".to_vec()));
    v.push(("unterminated_string".into(), b"fn main(){\nlet x=\"abc".to_vec()));
    v.push(("unterminated_char".into(), b"let x='".to_vec()));
    v.push(("big_int".into(), b"let x=99999999999999999999999999999999999999\n".to_vec()));
    v.push(("big_float".into(), b"let x=1e999999999\n".to_vec()));
    v.push(("deep_generic".into(), format!("fn f(x:{}Int{}){{\n}}\n", rep("List[", 3000), rep("]", 3000)).into_bytes()));
    v
}

/// What `siq ARGS` printed, the status, and whether it was killed; the compiler's own failures (a trap, a crash, a
/// hang) are everything but status 0, 1 (diagnostics) and 2 (a file that cannot be read).
fn siq_files(args: &[&str], files: &[&Path], secs: u64) -> Out {
    let mut cmd = Command::new(siq());
    cmd.args(args);
    for f in files {
        cmd.arg(f);
    }
    run_limited(cmd, secs)
}

fn is_failure(o: &Out) -> bool {
    o.status != 0 && o.status != 1 && o.status != 2
}

fn describe(o: &Out) -> String {
    let what = if o.status == TIMED_OUT { "hung".to_string() } else { format!("ended with status {}", o.status) };
    let tail: Vec<&str> = o.stderr.lines().rev().take(3).collect();
    format!("{what}: {}", tail.into_iter().rev().collect::<Vec<_>>().join(" | "))
}

/// The diagnostic codes `siq check --brief` printed for each file, in order.
fn codes_of(stdout: &str) -> Vec<(String, String)> {
    let mut v = vec![];
    for l in stdout.lines() {
        let mut it = l.split_whitespace();
        if let (Some(loc), Some(code)) = (it.next(), it.next()) {
            if let Some(file) = loc.split(':').next() {
                v.push((file.to_string(), code.to_string()));
            }
        }
    }
    v
}

/// Feed files to `siq check` and `siq fmt`; the findings.
fn fuzz_compiler(inputs: &[(String, Vec<u8>)]) -> Vec<String> {
    let dir = scratch("fuzzc");
    let dir2 = scratch("fuzzc2");
    let mut names = vec![];
    for (i, (_, bytes)) in inputs.iter().enumerate() {
        let n = format!("m{i}.sq");
        std::fs::write(dir.join(&n), bytes).unwrap();
        std::fs::write(dir2.join(&n), bytes).unwrap();
        names.push(n);
    }
    let index = |n: &str| -> usize { n.trim_start_matches('m').trim_end_matches(".sq").parse().unwrap() };
    let label = |n: &str| -> String { inputs[index(n)].0.clone() };
    let mut findings = vec![];
    let keep = |kind: &str, name: &str, why: String, findings: &mut Vec<String>| {
        let i = index(name);
        let path = failures_dir("compiler").join(format!("{}-{}.sq", kind, inputs[i].0));
        let _ = std::fs::write(&path, &inputs[i].1);
        findings.push(format!("{kind} on `{}` ({}): {why}", label(name), path.display()));
    };
    // check, a batch at a time; a batch that fails is split to name the files
    let batches: Vec<&[String]> = names.chunks(20).collect();
    let results = parallel(&batches, |batch| {
        let paths: Vec<PathBuf> = batch.iter().map(|n| dir.join(n)).collect();
        let refs: Vec<&Path> = paths.iter().map(|p| p.as_path()).collect();
        let o = siq_files(&["check", "--brief"], &refs, 120);
        if o.status == 0 || o.status == 1 {
            return (vec![], o.stdout);
        }
        // A file that cannot be read ends the command (status 2), so the rest is run file by file.
        let singles = parallel(batch, |n| {
            let p = dir.join(n);
            let o1 = siq_files(&["check", "--brief"], &[p.as_path()], 60);
            (is_failure(&o1).then(|| (n.clone(), describe(&o1))), o1.stdout)
        });
        let bad = singles.iter().filter_map(|(b, _)| b.clone()).collect::<Vec<_>>();
        (bad, singles.into_iter().map(|(_, out)| out).collect::<Vec<_>>().join(""))
    });
    let mut before = std::collections::BTreeMap::new();
    for (bad, stdout) in &results {
        for (n, why) in bad {
            keep("check", n, why.clone(), &mut findings);
        }
        for (f, c) in codes_of(stdout) {
            before.entry(f).or_insert_with(Vec::new).push(c);
        }
    }
    // fmt in place on the copies, then once more with --check: formatting is stable and keeps the program's meaning.
    let fmt_names: Vec<String> = names.clone();
    let fmt_batches: Vec<&[String]> = fmt_names.chunks(20).collect();
    let results = parallel(&fmt_batches, |batch| {
        let paths: Vec<PathBuf> = batch.iter().map(|n| dir2.join(n)).collect();
        let refs: Vec<&Path> = paths.iter().map(|p| p.as_path()).collect();
        let o = siq_files(&["fmt"], &refs, 120);
        if o.status == 0 || o.status == 1 {
            return vec![];
        }
        let singles = parallel(batch, |n| {
            let p = dir2.join(n);
            let _ = std::fs::write(&p, &inputs[index(n)].1);
            let o1 = siq_files(&["fmt"], &[p.as_path()], 60);
            is_failure(&o1).then(|| (n.clone(), describe(&o1)))
        });
        singles.into_iter().flatten().collect::<Vec<_>>()
    });
    for bad in results {
        for (n, why) in bad {
            keep("fmt", &n, why, &mut findings);
        }
    }
    // the formatted files that were accepted: stable, and the same diagnostics
    let accepted: Vec<String> = fmt_names
        .iter()
        .filter(|n| {
            let o = siq_files(&["fmt", "--check"], &[dir2.join(n).as_path()], 60);
            !o.stderr.contains("syntax errors") && !is_failure(&o) && !o.stderr.contains("cannot")
        })
        .cloned()
        .collect();
    for chunk in accepted.chunks(20) {
        let paths: Vec<PathBuf> = chunk.iter().map(|n| dir2.join(n)).collect();
        let refs: Vec<&Path> = paths.iter().map(|p| p.as_path()).collect();
        let o = siq_files(&["fmt", "--check"], &refs, 120);
        if o.status != 0 {
            for n in chunk {
                let o1 = siq_files(&["fmt", "--check"], &[dir2.join(n).as_path()], 60);
                if o1.status != 0 {
                    let formatted = std::fs::read(dir2.join(n)).unwrap_or_default();
                    let _ = std::fs::write(failures_dir("compiler").join(format!("fmt-stable-{n}.formatted.sq")), formatted);
                    keep("fmt-stable", n, format!("a second `fmt` still changes the file ({}{})", o1.stdout.lines().next().unwrap_or(""), o1.stderr.lines().next().unwrap_or("")), &mut findings);
                }
            }
        }
        let after = siq_files(&["check", "--brief"], &refs, 120);
        let mut after_codes = std::collections::BTreeMap::new();
        for (f, c) in codes_of(&after.stdout) {
            after_codes.entry(f).or_insert_with(Vec::new).push(c);
        }
        for n in chunk {
            let key = dir2.join(n).to_string_lossy().to_string();
            let b = before.iter().find(|(k, _)| Path::new(k).file_name() == Path::new(n).file_name()).map(|(_, v)| v.clone()).unwrap_or_default();
            let a = after_codes.iter().find(|(k, _)| Path::new(k).file_name() == Path::new(&key).file_name()).map(|(_, v)| v.clone()).unwrap_or_default();
            if a != b {
                keep("fmt-meaning", n, format!("`check` said {b:?} before formatting and {a:?} after"), &mut findings);
            }
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&dir2);
    findings
}

#[test]
fn the_front_end_survives_mutated_programs() {
    let iters = env_num("SIQ_FUZZ_ITERS", 120) as usize;
    let mut rng = Rng::new(env_num("SIQ_FUZZ_SEED", 1));
    let seeds = program_seeds();
    assert!(seeds.len() > 20, "{} program seeds", seeds.len());
    let mut inputs: Vec<(String, Vec<u8>)> = vec![];
    // the corpus of earlier findings first
    for f in files_in(&tests_dir().join("fuzz/corpus/compiler")) {
        inputs.push((format!("corpus-{}", f.file_name().unwrap().to_string_lossy()), std::fs::read(&f).unwrap()));
    }
    for i in 0..iters {
        let seed = rng.pick(&seeds).clone();
        let bytes = mutate(&mut rng, &seed, &seeds, &SQ_DICT);
        inputs.push((format!("mut{i}"), bytes));
    }
    let findings = fuzz_compiler(&inputs);
    assert!(findings.is_empty(), "{} findings:\n{}", findings.len(), findings.join("\n"));
}

#[test]
fn the_front_end_survives_stress_inputs() {
    let findings = fuzz_compiler(&stress_inputs());
    assert!(findings.is_empty(), "{} findings:\n{}", findings.len(), findings.join("\n"));
}

/// Found by the first run of the mutations: a source file that is not UTF-8 (one stray byte is enough) went to the lexer
/// as a `Str`, which trapped (`index out of bounds`) in `check`, `fmt`, `run` and `build`. Now the file is refused as
/// unreadable (`srcread.sq`, status 2).
#[test]
fn a_source_file_that_is_not_utf8_is_refused_not_crashed_on() {
    let dir = scratch("fuzz-utf8");
    std::fs::write(dir.join("t.sq"), b"fn main(){\nprint(\"caf\xe9\")\n}\n").unwrap();
    for args in [vec!["check", "t.sq"], vec!["run", "t.sq"], vec!["fmt", "t.sq"], vec!["fmt", "--check", "t.sq"], vec!["build", "t.sq", "-o", "t.out"], vec!["check", "--json", "t.sq"]] {
        let o = common::siq_in(&dir, &args);
        assert!(o.status == 1 || o.status == 2, "{args:?}: status {}: {}{}", o.status, o.stdout, o.stderr);
        assert!(o.stderr.contains("cannot read `t.sq`"), "{args:?}: {}{}", o.stdout, o.stderr);
    }
    for f in files_in(&tests_dir().join("fuzz/corpus/compiler")) {
        let o = siq_files(&["check", "--brief"], &[f.as_path()], 60);
        assert_eq!(o.status, 2, "{}: {}", f.display(), describe(&o));
    }
    // valid UTF-8 with non-ASCII text is read as before
    std::fs::write(dir.join("ok.sq"), "fn main(){\nprint(\"café 日本\")\n}\n").unwrap();
    let o = common::siq_in(&dir, &["run", "ok.sq"]);
    assert_eq!((o.status, o.stdout.as_str()), (0, "café 日本\n"), "{}", o.stderr);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Found by the language server's mutated sessions: a `let` or `var` without a value (`let a`), when blanks, a comment or the end
/// of the file came after the name, took the text from the start of the next token back to the end of the name for the type to
/// show, a slice with its end before its start, and the compiler trapped (`byte range 18..15`) in `check`, `fmt`, `fix`, the
/// language server and `mcp`. It is the error E0100 now, whatever follows the name.
#[test]
fn a_binding_without_a_value_is_an_error_whatever_follows_the_name() {
    let dir = scratch("fuzz-noinit");
    let cases: [(&str, &str); 12] = [
        ("blanks-newline", "fn f(){\n  let a  \n}\n"),
        ("blanks-comment", "fn f(){\n  let a  // c\n}\n"),
        ("blanks-brace", "fn f(){\n  let a  }\n"),
        ("end-of-file", "fn f(){\n  let a"),
        ("blank-end-of-file", "fn f(){\n  let a "),
        ("var-end-of-file", "fn f(){\n  var a"),
        ("var-blanks", "fn f(){\n  var a   \n}\n"),
        ("typed-blanks", "fn f(){\n  var a: Int   \n}\n"),
        ("let-typed-blanks", "fn f(){\n  let a: Int   // c\n}\n"),
        ("crlf", "fn f(){\r\n  let a  \r\n}\r\n"),
        ("tabs", "fn f(){\n\tlet a\t\t\n}\n"),
        ("pattern", "fn f(){\n  let (a, b)  \n}\n"),
    ];
    for (name, text) in cases {
        let file = format!("{name}.sq");
        std::fs::write(dir.join(&file), text).unwrap();
        for args in [vec!["check", &file], vec!["check", "--json", &file], vec!["fmt", "--check", &file], vec!["fmt", &file], vec!["fix", &file]] {
            let o = common::siq_in(&dir, &args);
            assert!(o.status == 1 || o.status == 2, "{name} {args:?}: {}: {}{}", o.status, o.stdout, o.stderr);
            assert!(!o.stderr.contains("byte range") && !o.stdout.contains("byte range"), "{name} {args:?}: {}{}", o.stdout, o.stderr);
        }
        std::fs::write(dir.join(&file), text).unwrap();
        let o = common::siq_in(&dir, &["check", &file]);
        // since 9.448 a binding cut off by the end of the file reports the open blocks (E0005); the cases that continue report E0100
        assert!(o.stdout.contains("E0100") || o.stderr.contains("E0100") || o.stdout.contains("E0005") || o.stderr.contains("E0005"), "{name}: {}{}", o.stdout, o.stderr);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

// --------------------------------------------------------------------------------------------- library parsers

struct Kind {
    name: &'static str,
    seeds: Vec<Vec<u8>>,
    dict: &'static [&'static str],
}

fn text_seeds(xs: &[&str]) -> Vec<Vec<u8>> {
    xs.iter().map(|s| s.as_bytes().to_vec()).collect()
}

/// The PEM blocks in the test programs that start TLS (certificates of a small test authority).
fn pem_seeds() -> Vec<Vec<u8>> {
    let src = std::fs::read_to_string(tests_dir().join("slow/tls_loopback.sq")).unwrap();
    let mut out = vec![];
    let mut at = 0;
    while let Some(i) = src[at..].find("-----BEGIN CERTIFICATE-----") {
        let from = at + i;
        let Some(j) = src[from..].find("-----END CERTIFICATE-----") else { break };
        let end = from + j + "-----END CERTIFICATE-----".len();
        out.push(src[from..end].replace("\\n", "\n").into_bytes());
        at = end;
    }
    out
}

/// The test authority of `slow/tls_loopback.sq`: the chain (leaf and intermediate), the leaf's key and the root, as PEM.
fn authority() -> (String, String, String) {
    let src = std::fs::read_to_string(tests_dir().join("slow/tls_loopback.sq")).unwrap();
    let get = |name: &str| -> String {
        let head = format!("fn {name}()->Str{{\n\"");
        let from = src.find(&head).unwrap_or_else(|| panic!("no `{name}` in tls_loopback.sq")) + head.len();
        let to = from + src[from..].find("\"\n}").unwrap();
        src[from..to].replace("\\n", "\n")
    };
    (get("chain"), get("key"), get("root"))
}

/// A bundle for the `chain` kind: the chain's two certificates and then the root, one of them damaged (at element `node`
/// of the tree with damage `op` when given, else at random).
fn chain_bundle(rng: &mut Rng, ders: &[Vec<u8>], which: usize, node: Option<(usize, usize)>) -> Vec<u8> {
    let mut parts: Vec<Vec<u8>> = ders.to_vec();
    let mut tree = der::parse(&parts[which]).expect("a certificate of the test authority is DER");
    match node {
        Some((i, op)) => der::damage(&mut tree, i, op, rng),
        None => {
            for _ in 0..1 + rng.below(3) {
                let i = rng.below(der::count(&tree) as u64) as usize;
                der::damage(&mut tree, i, rng.below(12) as usize, rng);
            }
        }
    }
    parts[which] = der::encode(&tree);
    // now and then the order or the number of certificates is wrong too
    if node.is_none() && rng.chance(1, 6) {
        match rng.below(4) {
            0 => parts.swap(0, 1),
            1 => {
                parts.remove(0);
            }
            2 => parts.push(parts[0].clone()),
            _ => parts.reverse(),
        }
    }
    parts.iter().map(|d| der::pem("CERTIFICATE", d)).collect::<String>().into_bytes()
}

/// The inputs of the kinds that are not made by `mutate` alone: certificates damaged field by field, keys in PEM.
fn structured_inputs(kind: &str, rng: &mut Rng, iters: usize) -> Vec<Vec<u8>> {
    let (chain, key, root) = authority();
    let mut ders = der::pem_blocks(&chain, "CERTIFICATE");
    ders.extend(der::pem_blocks(&root, "CERTIFICATE"));
    let mut out = vec![];
    if kind == "chain" {
        // the unharmed bundle, then a systematic walk (every element of every certificate, every damage, spread over the
        // run by a stride), then random damages
        out.push(ders.iter().map(|d| der::pem("CERTIFICATE", d)).collect::<String>().into_bytes());
        let nodes: Vec<usize> = ders.iter().map(|d| der::count(&der::parse(d).unwrap())).collect();
        let space: usize = nodes.iter().sum::<usize>() * 12;
        for i in 0..iters {
            let mut at = (i * 7919) % space;
            let mut which = 0;
            while at >= nodes[which] * 12 {
                at -= nodes[which] * 12;
                which += 1;
            }
            out.push(chain_bundle(rng, &ders, which, Some((at / 12, at % 12))));
        }
        for _ in 0..iters {
            let which = rng.below(ders.len() as u64) as usize;
            out.push(chain_bundle(rng, &ders, which, None));
        }
    } else {
        let key_der = der::pem_blocks(&key, "PRIVATE KEY").remove(0);
        out.push(key.clone().into_bytes());
        for i in 0..iters {
            let tree_nodes = der::count(&der::parse(&key_der).unwrap());
            let mut tree = der::parse(&key_der).unwrap();
            if i % 2 == 0 {
                der::damage(&mut tree, (i / 2) % tree_nodes, (i / 2 / tree_nodes) % 12 + (i / 7), rng);
            } else {
                for _ in 0..1 + rng.below(3) {
                    let at = rng.below(tree_nodes as u64) as usize;
                    der::damage(&mut tree, at, rng.below(12) as usize, rng);
                }
            }
            let label = if rng.chance(1, 2) { "PRIVATE KEY" } else { "EC PRIVATE KEY" };
            out.push(der::pem(label, &der::encode(&tree)).into_bytes());
        }
    }
    out
}

const HTTP_DICT: &[&str] = &[
    "\r\n", "\r\n\r\n", "\n", "HTTP/1.1", "HTTP/1.0", "HTTP/2", " 200 OK", " 100 Continue", " 101 ", " 204 ", " 304 ", "Content-Length: ", "Content-Length: 99999999999999", "Content-Length: -1", "Content-Length: 0", "Content-Length: 1, 2", "Transfer-Encoding: chunked",
    "Transfer-Encoding: ", "Expect: 100-continue", "Connection: close", ":", ";ext=1", "0\r\n\r\n", "FFFFFFFFFFFF\r\n", "7fffffffffffffff\r\n", "-1\r\n", "g\r\n", "\r\n0\r\n", "GET ", "POST ", "HEAD ", " HTTP/1.1\r\n", "?", "%", "\0", "é",
];

/// Starting points per kind.
fn kinds(seed_dir: &Path) -> Vec<Kind> {
    let from_gen = |prefixes: &[&str]| -> Vec<Vec<u8>> {
        files_in(seed_dir).into_iter().filter(|p| prefixes.iter().any(|x| p.file_name().unwrap().to_string_lossy().starts_with(x))).map(|p| std::fs::read(p).unwrap()).collect()
    };
    let mut png = from_gen(&["png_"]);
    for f in files_in(&tests_dir().join("png/suite")) {
        let b = std::fs::read(&f).unwrap();
        if b.len() < 1500 && png.len() < 80 {
            png.push(b);
        }
    }
    let mut pem = pem_seeds();
    pem.push(b"-----BEGIN CERTIFICATE-----\nMIIB\n-----END CERTIFICATE-----\n".to_vec());
    vec![
        Kind {
            name: "json",
            seeds: text_seeds(&["{\"a\":[1,2.5,{\"b\":null}],\"c\":\"x\\u00e9\\n\",\"d\":true}", "[1e5,-0.5,\"\\ud83d\\ude00\"]", "\"text\"", "123", "{}", "[[[[[]]]]]", "{\"k\":{\"k\":{\"k\":1}}}"]),
            dict: &["{", "}", "[", "]", "\"", "\\", ",", ":", "null", "true", "false", "1e999", "-0", "\\u0000", "\\ud800", "\\udc00", "0.", "-", "e+", ".5", "é", "€", "日本"],
        },
        Kind {
            name: "url",
            seeds: text_seeds(&["http://user:pw@example.com:8080/a/b?x=1&y=%20z#frag", "https://[::1]:443/", "http://a.b/%zz%41?q=%E3%81", "/relative?x=y", "mailto:a@b", "ftp://h/p;q"]),
            dict: &["://", "%", "%zz", "%00", "%ff", "[", "]", "[::1]", "@", ":99999", ":", "?", "#", "..", "/", "&", "=", "+", "\\", " ", "é"],
        },
        Kind { name: "compress", seeds: from_gen(&["gz", "zlib", "raw"]), dict: &[] },
        Kind {
            name: "regex",
            seeds: text_seeds(&["a(b|c)*d", "[a-z]+\\d{2,3}", "^\\w+@\\w+\\.com$", "(?:x+)+y", "a.*?b", "[^0-9]\\b", "(a|b)(c|d)(e|f)", "\\s*\\S+"]),
            dict: &["(", ")", "[", "]", "*", "+", "?", "{2,3}", "{99999}", "{,5}", "\\", "|", "^", "$", "(?:", "[^", "\\d", "\\w", "\\b", ".*", "-", "[]", "[a-", "{", "}", "\\x", "é"],
        },
        Kind {
            name: "template",
            seeds: text_seeds(&["<h1>[[title]]</h1>[[if user]]hi [[user]][[else]]who?[[end]]", "[[for i, it in items]][[i]]: [[it]] [[end]]", "[[# comment]][['[[']] [[raw title]] [[n]]", "[[if not n]]x[[end]]", "[[for x in items]][[x]][[end]]"]),
            dict: &["[[", "]]", "[[if ", "[[for ", " in ", "[[end]]", "[[else]]", "[[#", "[[raw ", "not ", ".", "title", "items", "n", "user", "[['", "'"],
        },
        Kind { name: "png", seeds: png, dict: &[] },
        Kind { name: "asset", seeds: from_gen(&["asset"]), dict: &[] },
        Kind {
            name: "csv",
            seeds: text_seeds(&["a,b,c\n1,2,3\n", "\"q,1\",\"x\"\"y\",z\r\n", "a;b\n\n", "\"unterminated", ",,,\n,\n"]),
            dict: &["\"", ",", "\n", "\r\n", "\"\"", ",\"", "\",", "\r"],
        },
        Kind {
            name: "base64",
            seeds: text_seeds(&["aGVsbG8gd29ybGQ=", "AAECAwQF", "YQ==", "a-_b", "====", "aGk"]),
            dict: &["=", "==", "-", "_", "+", "/", " ", "\n", "!", "é"],
        },
        Kind {
            name: "date",
            seeds: text_seeds(&["2026-11-15", "2026-11-15T12:30:00Z", "2026-11-15 12:30:00", "1h30m", "2d4h", "90s", "1w", "0s"]),
            dict: &["-", ":", "T", "Z", "+", " ", "9999", "0000", "13", "32", "99", "h", "m", "s", "d", "w", "ms", "-1", "0"],
        },
        Kind { name: "cert", seeds: pem, dict: &["-----BEGIN CERTIFICATE-----", "-----END CERTIFICATE-----", "\n", "=", "A", "MII", "/", "+"] },
        // 6.3c3: the typed decode of `std.json`, the readers of HTTP (on a loopback connection), the records of TLS, a
        // chain damaged field by field and a key in PEM given to `tls.identity`.
        Kind {
            name: "json_typed",
            seeds: text_seeds(&[
                "{\"n\":-3,\"a_i8\":-128,\"a_u16\":65535,\"a_u32\":4294967295,\"a_u64\":9223372036854775807,\"x\":1.5,\"y\":-0.25,\"yes\":true,\"s\":\"t\\u00e9\",\"ch\":\"c\",\"xs\":[1,2,3],\"m\":{\"a\":1,\"b\":2},\"om\":{\"k\":\"v\"},\"o\":null,\"t\":[7,\"seven\"],\"inner\":{\"a\":1,\"b\":2,\"c\":0.5,\"kids\":[{\"a\":0,\"b\":0,\"c\":0,\"kids\":[]}]},\"shapes\":[\"Dot\",{\"Circle\":2.5},{\"Rect\":{\"w\":1,\"h\":2}},{\"Pair\":[1,\"x\"]},{\"Nest\":[\"Dot\"]}],\"set\":[3,1,2],\"nothing\":null,\"pm\":[[1,\"one\"],[2,\"two\"]]}",
                "[\"Dot\",{\"Circle\":1},{\"Rect\":{\"w\":1,\"h\":2}},{\"Pair\":[1,\"x\"]},{\"Nest\":[{\"Nest\":[]}]}]",
                "{\"a\":1,\"b\":18446744073709551615,\"c\":1e3,\"kids\":[]}",
                "[1,\"a\",true]",
                "[[1,2],[3]]",
                "{\"x\":{\"n\":1}}",
                "18446744073709551616",
                "9223372036854775808.0",
                "-9223372036854775809",
                "1.8446744073709552e19",
                "null",
                "\"c\"",
            ]),
            dict: &[
                "18446744073709551615", "18446744073709551616", "9223372036854775807", "9223372036854775808", "-9223372036854775808", "-9223372036854775809", "1.8446744073709552e19", "9.223372036854775808e18", "4294967296", "-129", "256", "65536", "1e30", "-1e30", "1e999",
                "0.5", "-0", "null", "\"Dot\"", "{\"Nest\":", "{\"Rect\":", "{\"Pair\":", "[]", "{}", ",", ":", "\"kids\"", "\"shapes\"", "\"t\":", "\"pm\":", "\"set\":",
            ],
        },
        Kind {
            name: "http_req",
            seeds: text_seeds(&[
                "GET /a/b?x=1&y=2 HTTP/1.1\r\nHost: example.com\r\nUser-Agent: t\r\nAccept: */*\r\n\r\n",
                "POST /submit HTTP/1.1\r\nHost: h\r\nContent-Type: text/plain\r\nContent-Length: 11\r\n\r\nhello world",
                "POST /c HTTP/1.1\r\nHost: h\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nhello\r\n6;ext=1\r\n world\r\n0\r\nTrailer: x\r\n\r\n",
                "PUT /e HTTP/1.1\r\nHost: h\r\nExpect: 100-continue\r\nContent-Length: 3\r\n\r\nabc",
                "GET / HTTP/1.0\n\n",
                "GET /a%20b?q=%zz HTTP/1.1\r\nHost: h\r\nConnection: close\r\n\r\n",
            ]),
            dict: HTTP_DICT,
        },
        Kind {
            name: "http_resp",
            seeds: text_seeds(&[
                "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: 5\r\n\r\nhello",
                "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nhello\r\n0\r\n\r\n",
                "HTTP/1.1 100 Continue\r\n\r\nHTTP/1.1 204 No Content\r\n\r\n",
                "HTTP/1.0 200 OK\r\nConnection: close\r\n\r\nbody until the end",
                "HTTP/1.1 301 Moved\r\nLocation: /x\r\nContent-Length: 0\r\n\r\n",
                "HTTP/1.1 200 OK\r\nTransfer-Encoding: gzip, chunked\r\n\r\n3;a=b\r\nabc\r\nA\r\n0123456789\r\n0\r\nX: y\r\n\r\n",
            ]),
            dict: HTTP_DICT,
        },
        Kind {
            name: "http_serve",
            seeds: text_seeds(&[
                "GET /a HTTP/1.1\r\nHost: h\r\n\r\nGET /b HTTP/1.1\r\nHost: h\r\nConnection: close\r\n\r\n",
                "POST /a HTTP/1.1\r\nContent-Length: 2\r\n\r\nhiPOST /b HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n1\r\nx\r\n0\r\n\r\nGET /c HTTP/1.1\r\n\r\n",
            ]),
            dict: HTTP_DICT,
        },
        Kind { name: "tls", seeds: from_gen(&["tls_"]), dict: &[] },
        Kind { name: "chain", seeds: vec![], dict: &[] },
        Kind { name: "pemkey", seeds: vec![], dict: &[] },
    ]
}

/// The library under fuzzing: the standard library with the two private certificate functions made public, and the
/// driver built natively against it. Returns the executable.
fn build_driver() -> PathBuf {
    let dir = scratch("fuzzlib");
    let std_copy = dir.join("std");
    std::fs::create_dir_all(&std_copy).unwrap();
    for f in files_in(&Path::new(env!("CARGO_MANIFEST_DIR")).join("std")) {
        let name = f.file_name().unwrap().to_string_lossy().to_string();
        if name == "tls.sq" {
            // (`Cert` and `PubKey` too: a `pub` function may not name a private type in its signature, E0537; every edit must land,
            // or the driver would be built against something else than it was written for)
            let mut t = std::fs::read_to_string(&f).unwrap();
            for (from, to) in [("\nfn parse_cert(", "\npub fn parse_cert("), ("\nfn verify_chain(", "\npub fn verify_chain("), ("\nstruct Cert{", "\npub struct Cert{"), ("\nstruct PubKey{", "\npub struct PubKey{")] {
                assert!(t.contains(from), "std/tls.sq has no `{}` any more: the fuzz harness must follow it", from.trim());
                t = t.replacen(from, to, 1);
            }
            t.push_str(&std::fs::read_to_string(tests_dir().join("fuzz/hooks_tls.sq")).unwrap());
            std::fs::write(std_copy.join(&name), t).unwrap();
        } else if name == "http.sq" {
            let mut t = std::fs::read_to_string(&f).unwrap();
            t.push_str(&std::fs::read_to_string(tests_dir().join("fuzz/hooks_http.sq")).unwrap());
            std::fs::write(std_copy.join(&name), t).unwrap();
        } else {
            std::fs::copy(&f, std_copy.join(&name)).unwrap();
        }
    }
    let exe = dir.join(if cfg!(windows) { "lib.exe" } else { "lib" });
    let src = tests_dir().join("fuzz/lib.sq");
    let o = common::siq_in(&dir, &["build", &src.to_string_lossy(), "--std", &std_copy.to_string_lossy(), "-o", &exe.to_string_lossy()]);
    assert_eq!(o.status, 0, "the fuzz driver does not build:\n{}{}", o.stdout, o.stderr);
    exe
}

/// The inputs of one kind packed into one file: repeated `name length (4 bytes, little endian), name, data length, data`
/// (making thousands of small files is slow on some disks).
fn pack(inputs: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut out = vec![];
    for (name, data) in inputs {
        out.extend((name.len() as u32).to_le_bytes());
        out.extend(name.as_bytes());
        out.extend((data.len() as u32).to_le_bytes());
        out.extend(data);
    }
    out
}

/// Run the driver on `inputs`; the names of the inputs it could not survive, and the properties that failed.
fn run_driver(exe: &Path, kind: &str, auth: &Path, inputs: &[(String, Vec<u8>)]) -> Vec<(String, String)> {
    let mut findings = vec![];
    let mut remaining: Vec<(String, Vec<u8>)> = inputs.to_vec();
    remaining.sort();
    let work = scratch("fuzzrun");
    for _round in 0..30 {
        let file = work.join(format!("{kind}.pack"));
        std::fs::write(&file, pack(&remaining)).unwrap();
        let mut cmd = Command::new(exe);
        cmd.arg(kind).arg(&file).arg(auth);
        let o = run_limited(cmd, 180);
        let mut printed = std::collections::BTreeSet::new();
        for l in o.stdout.lines() {
            if let Some((name, rest)) = l.split_once(' ') {
                printed.insert(name.to_string());
                if rest.contains("BAD") {
                    findings.push((name.to_string(), rest.to_string()));
                }
            }
        }
        if o.status == 0 {
            break;
        }
        // The first input in name order that printed nothing is the one that was running.
        let culprit = remaining.iter().find(|(n, _)| !printed.contains(n)).map(|(n, _)| n.clone());
        match culprit {
            Some(c) => {
                findings.push((c.clone(), if o.status == TIMED_OUT { "hung".to_string() } else { format!("ended with status {}: {}", o.status, o.stderr.lines().rev().find(|l| l.starts_with("error")).unwrap_or("")) }));
                remaining.retain(|(n, _)| n != &c);
                // what ran before it is done
                remaining.retain(|(n, _)| !printed.contains(n));
            }
            None => {
                findings.push(("(all)".to_string(), format!("ended with status {} after printing every file", o.status)));
                break;
            }
        }
    }
    let _ = std::fs::remove_dir_all(&work);
    findings
}

/// What the driver prints for each of `inputs` (in order, one line each).
fn driver_lines(exe: &Path, kind: &str, auth: &Path, inputs: &[(String, Vec<u8>)]) -> Vec<(String, String)> {
    let work = scratch("fuzzcanary");
    let file = work.join(format!("{kind}.pack"));
    std::fs::write(&file, pack(inputs)).unwrap();
    let mut cmd = Command::new(exe);
    cmd.arg(kind).arg(&file).arg(auth);
    let o = run_limited(cmd, 180);
    let _ = std::fs::remove_dir_all(&work);
    assert_eq!(o.status, 0, "{kind}: the driver ended with status {}: {}{}", o.status, o.stdout, o.stderr);
    o.stdout.lines().filter_map(|l| l.split_once(' ')).map(|(n, r)| (n.to_string(), r.to_string())).collect()
}

/// The unharmed inputs get where they should: a run in which every input is refused at the first byte (a wrong test
/// authority, a seed that is not read) would pass the fuzzing and prove nothing.
fn canaries(exe: &Path, auth: &Path, seed_dir: &Path) {
    let line_of = |lines: &[(String, String)], name: &str| lines.iter().find(|(n, _)| n == name).unwrap_or_else(|| panic!("no line for {name}")).1.clone();
    // TLS: the honest handshake, its pieces and its data
    let tls: Vec<(String, Vec<u8>)> = files_in(seed_dir).into_iter().filter(|p| p.file_name().unwrap().to_string_lossy().starts_with("tls_")).map(|p| (p.file_name().unwrap().to_string_lossy().to_string(), std::fs::read(&p).unwrap())).collect();
    let lines = driver_lines(exe, "tls", auth, &tls);
    for (name, want) in [
        ("tls_raw_client", "ok c=5/"),
        ("tls_pieces_client", "ok c=5/"),
        ("tls_raw_server", "s=5/"),
        ("tls_flight", "ok c=5/"),
        ("tls_client_finished", "ok c=1/false/0/0 s=5/"),
        ("tls_data", "c=5/false/1/0 s=5/false/1/0 | ok c=5/false/1/0 s=5/false/1/0"),
        ("tls_key_update", "ok c=5/false/0/1 s=5/false/0/1 | ok c=5/false/0/1 s=5/false/0/1"),
    ] {
        let got = line_of(&lines, name);
        assert!(got.contains(want), "{name}: {got:?} does not contain {want:?}");
    }
    // the chain of the test authority is trusted for `localhost` on the three dates it is checked at: now, before, after
    let (chain, _key, root) = authority();
    let clean = format!("{chain}{root}").into_bytes();
    let lines = driver_lines(exe, "chain", auth, &[("clean".to_string(), clean)]);
    assert!(line_of(&lines, "clean").starts_with("+++"), "the chain of the test authority: {:?}", line_of(&lines, "clean"));
    // HTTP and JSON
    let http = |kind: &str, text: &str| line_of(&driver_lines(exe, kind, auth, &[("x".to_string(), text.as_bytes().to_vec())]), "x");
    let got = http("http_req", "POST /a/b?x=1 HTTP/1.1\r\nHost: h\r\nContent-Length: 5\r\n\r\nhello");
    assert!(got.starts_with("ok 4 4 3 HTTP/1.1 2 5 5"), "{got:?}");
    let got = http("http_resp", "HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\nhello");
    assert!(got.starts_with("ok 200 true 1 5 5"), "{got:?}");
    let got = http("http_serve", "GET /a HTTP/1.1\r\nHost: h\r\n\r\nGET /b HTTP/1.1\r\nHost: h\r\n\r\n");
    // (the second answer is written to a peer that has closed: whether that is already an error depends on the system)
    assert!(matches!(got.as_str(), "ok 1" | "ok 2"), "{got:?}");
    let doc = kinds(seed_dir).into_iter().find(|k| k.name == "json_typed").unwrap().seeds.remove(0);
    let got = driver_lines(exe, "json_typed", auth, &[("x".to_string(), doc)]).remove(0).1;
    assert!(!got.starts_with("- "), "the document of the typed decode is refused: {got:?}");
}

#[test]
fn the_library_parsers_survive_mutated_inputs() {
    let iters = env_num("SIQ_FUZZ_ITERS", 120) as usize;
    let seed = env_num("SIQ_FUZZ_SEED", 1);
    let exe = build_driver();
    let seed_dir = scratch("fuzzgen");
    // the test authority, for the TLS kinds
    let auth = scratch("fuzzauth");
    let (chain, key, root) = authority();
    std::fs::write(auth.join("chain.pem"), chain).unwrap();
    std::fs::write(auth.join("key.pem"), key).unwrap();
    std::fs::write(auth.join("root.pem"), root).unwrap();
    let o = Command::new(&exe).arg("gen").arg(&seed_dir).arg(&auth).output().unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    canaries(&exe, &auth, &seed_dir);
    let mut all = vec![];
    for k in kinds(&seed_dir) {
        let structured = k.name == "chain" || k.name == "pemkey";
        assert!(structured || !k.seeds.is_empty(), "no seeds for {}", k.name);
        let mut rng = Rng::new(seed ^ (k.name.len() as u64 * 7919) ^ ((k.name.as_bytes()[0] as u64) << 8));
        let mut inputs: Vec<(String, Vec<u8>)> = vec![];
        // the corpus of earlier findings, and the seeds themselves
        for (i, f) in files_in(&tests_dir().join("fuzz/corpus").join(k.name)).into_iter().enumerate() {
            inputs.push((format!("a{i:04}"), std::fs::read(&f).unwrap()));
        }
        for (i, s) in k.seeds.iter().enumerate() {
            inputs.push((format!("b{i:04}"), s.clone()));
        }
        if structured {
            // the unharmed input first, then the damaged ones (`structured_inputs`)
            for (i, bytes) in structured_inputs(k.name, &mut rng, iters).into_iter().enumerate() {
                inputs.push((format!("c{i:04}"), bytes));
            }
        } else {
            for i in 0..iters {
                let s = rng.pick(&k.seeds).clone();
                inputs.push((format!("c{i:04}"), mutate(&mut rng, &s, &k.seeds, k.dict)));
            }
        }
        all.push((k.name, inputs));
    }
    let results = parallel(&all, |(name, inputs)| (*name, run_driver(&exe, name, &auth, inputs)));
    let mut findings = vec![];
    for (name, fs) in results {
        let inputs = &all.iter().find(|(n, _)| *n == name).unwrap().1;
        for (file, why) in fs {
            let keep = failures_dir(name).join(&file);
            if let Some((_, bytes)) = inputs.iter().find(|(n, _)| *n == file) {
                let _ = std::fs::write(&keep, bytes);
            }
            findings.push(format!("{name}: {file} {why} (kept as {})", keep.display()));
        }
    }
    assert!(findings.is_empty(), "{} findings:\n{}", findings.len(), findings.join("\n"));
}

#[test]
fn mutations_are_deterministic_and_change_things() {
    let seeds = program_seeds();
    let mut a = Rng::new(5);
    let mut b = Rng::new(5);
    let x = mutate(&mut a, &seeds[0], &seeds, &SQ_DICT);
    let y = mutate(&mut b, &seeds[0], &seeds, &SQ_DICT);
    assert_eq!(x, y);
    let mut r = Rng::new(9);
    let changed = (0..50).filter(|_| mutate(&mut r, &seeds[1], &seeds, &SQ_DICT) != seeds[1]).count();
    assert!(changed > 40, "{changed} of 50 mutations changed the input");
}
