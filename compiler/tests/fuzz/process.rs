//! Fuzzing of the readers that are reached through the `siq` command (6.3c3): the language server's protocol input
//! (`siq lsp`, framing and JSON-RPC bodies) and the package manifest and lock file (`siq check`, `siq lock` and
//! `siq semver` in a package directory). The program under test is a process; a trap, a hang or an answer that is not
//! well formed is a finding. Inputs are deterministic from `SIQ_FUZZ_SEED`.
use super::*;

// ------------------------------------------------------------------------- the language server

const LSP_DICT: &[&str] = &[
    "\"method\"", "\"params\"", "\"id\"", "\"textDocument\"", "\"position\"", "\"line\"", "\"character\"", "\"range\"", "\"contentChanges\"", "\"uri\"", "\"text\"", "99999999999999999999", "9223372036854775807", "-1", "-9223372036854775808", "1e999", "0.5", "null",
    "[]", "{}", "[[[[[[[[", "{\"a\":{\"a\":{\"a\":", "\\u0000", "\\ud800", "\"initialize\"", "\"shutdown\"", "\"exit\"", "\"textDocument/hover\"", "\"textDocument/completion\"", "Content-Length: ", "\r\n\r\n", "\r\n", "Content-Type: x\r\n",
];

fn lsp_frame(body: &[u8]) -> Vec<u8> {
    let mut v = format!("Content-Length: {}\r\n\r\n", body.len()).into_bytes();
    v.extend_from_slice(body);
    v
}

/// The bodies of one editor session over `program`: open it, ask about places in it, change it, close it, shut down.
fn lsp_session(rng: &mut Rng, program: &str, changed: &str) -> Vec<String> {
    use common::json;
    let uri = "file:///fuzz/m.sq";
    let mut m = vec![
        "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\",\"params\":{\"capabilities\":{}}}".to_string(),
        "{\"jsonrpc\":\"2.0\",\"method\":\"initialized\",\"params\":{}}".to_string(),
        format!("{{\"jsonrpc\":\"2.0\",\"method\":\"textDocument/didOpen\",\"params\":{{\"textDocument\":{{\"uri\":{},\"languageId\":\"siqod\",\"version\":1,\"text\":{}}}}}}}", json::str(uri), json::str(program)),
    ];
    let lines = program.lines().count().max(1) as u64;
    let mut id = 2;
    let ask = |rng: &mut Rng, m: &mut Vec<String>, id: &mut i32| {
        let line = if rng.chance(1, 8) { rng.below(1 << 40) } else { rng.below(lines + 1) };
        let col = if rng.chance(1, 8) { rng.below(1 << 40) } else { rng.below(40) };
        let method = *rng.pick(&["textDocument/hover", "textDocument/definition", "textDocument/completion"]);
        m.push(format!("{{\"jsonrpc\":\"2.0\",\"id\":{id},\"method\":\"{method}\",\"params\":{{\"textDocument\":{{\"uri\":{}}},\"position\":{{\"line\":{line},\"character\":{col}}}}}}}", json::str(uri)));
        *id += 1;
    };
    for _ in 0..8 {
        ask(rng, &mut m, &mut id);
    }
    for method in ["textDocument/documentSymbol", "textDocument/formatting"] {
        m.push(format!("{{\"jsonrpc\":\"2.0\",\"id\":{id},\"method\":\"{method}\",\"params\":{{\"textDocument\":{{\"uri\":{}}}}}}}", json::str(uri)));
        id += 1;
    }
    let (a, b) = (rng.below(lines + 1), rng.below(lines + 1));
    m.push(format!(
        "{{\"jsonrpc\":\"2.0\",\"id\":{id},\"method\":\"textDocument/codeAction\",\"params\":{{\"textDocument\":{{\"uri\":{}}},\"range\":{{\"start\":{{\"line\":{},\"character\":0}},\"end\":{{\"line\":{},\"character\":{}}}}},\"context\":{{\"diagnostics\":[]}}}}}}",
        json::str(uri),
        a.min(b),
        a.max(b),
        rng.below(30)
    ));
    id += 1;
    m.push(format!("{{\"jsonrpc\":\"2.0\",\"method\":\"textDocument/didChange\",\"params\":{{\"textDocument\":{{\"uri\":{},\"version\":2}},\"contentChanges\":[{{\"text\":{}}}]}}}}", json::str(uri), json::str(changed)));
    for _ in 0..4 {
        ask(rng, &mut m, &mut id);
    }
    m.push(format!("{{\"jsonrpc\":\"2.0\",\"method\":\"textDocument/didClose\",\"params\":{{\"textDocument\":{{\"uri\":{}}}}}}}", json::str(uri)));
    m.push(format!("{{\"jsonrpc\":\"2.0\",\"id\":{id},\"method\":\"shutdown\"}}"));
    m.push("{\"jsonrpc\":\"2.0\",\"method\":\"exit\"}".to_string());
    m
}

/// Runs `siq lsp` on `input`; what is wrong with how it ended and with what it answered, if anything.
fn lsp_run(input: &[u8], secs: u64) -> Option<String> {
    let dir = scratch("fuzzlsp");
    let f = dir.join("in");
    std::fs::write(&f, input).unwrap();
    let mut cmd = Command::new(siq());
    cmd.arg("lsp").stdin(std::fs::File::open(&f).unwrap());
    let o = run_limited(cmd, secs);
    let _ = std::fs::remove_dir_all(&dir);
    if o.status != 0 && o.status != 1 {
        return Some(describe(&o));
    }
    // what it answers is framed, and every body is JSON
    let mut rest = o.stdout.as_str();
    while !rest.is_empty() {
        let Some(r) = rest.strip_prefix("Content-Length: ") else { return Some(format!("an answer that is not framed: {:?}", rest.chars().take(60).collect::<String>())) };
        let Some((n, r)) = r.split_once("\n\n") else { return Some("a header that does not end".to_string()) };
        let Ok(n) = n.trim().parse::<usize>() else { return Some(format!("Content-Length {n:?}")) };
        if r.len() < n || !r.is_char_boundary(n) {
            return Some(format!("an answer shorter ({}) than its Content-Length ({n})", r.len()));
        }
        if common::json::parse(&r[..n]).is_none() {
            return Some(format!("an answer that is not JSON: {:?}", r[..n].chars().take(100).collect::<String>()));
        }
        rest = &r[n..];
    }
    None
}

fn lsp_inputs(iters: usize) -> Vec<(String, Vec<u8>)> {
    let mut rng = Rng::new(env_num("SIQ_FUZZ_SEED", 1) ^ 0x15b);
    let seeds = program_seeds();
    let mut out: Vec<(String, Vec<u8>)> = vec![];
    for f in files_in(&tests_dir().join("fuzz/corpus/lsp")) {
        out.push((format!("corpus-{}", f.file_name().unwrap().to_string_lossy()), std::fs::read(&f).unwrap()));
    }
    for i in 0..iters {
        let program = String::from_utf8_lossy(rng.pick::<Vec<u8>>(&seeds)).to_string();
        let lossy = |b: Vec<u8>| String::from_utf8_lossy(&b).to_string();
        let bytes: Vec<u8> = match i % 4 {
            // a program broken by mutation, asked about at places that are often in the middle of something
            0 | 1 => {
                let broken = lossy(mutate(&mut rng, program.as_bytes(), &seeds, &SQ_DICT));
                let changed = lossy(mutate(&mut rng, broken.as_bytes(), &seeds, &SQ_DICT));
                lsp_session(&mut rng, &broken, &changed).iter().flat_map(|b| lsp_frame(b.as_bytes())).collect()
            }
            // one message with a mutated body, its length right
            2 => {
                let msgs = lsp_session(&mut rng, &program, &program);
                let at = rng.below(msgs.len() as u64) as usize;
                let mut v = vec![];
                for (k, b) in msgs.iter().enumerate() {
                    if k == at || rng.chance(1, 10) {
                        v.extend(lsp_frame(&mutate(&mut rng, b.as_bytes(), &[], LSP_DICT)));
                    } else {
                        v.extend(lsp_frame(b.as_bytes()));
                    }
                }
                v
            }
            // the whole stream mutated: framing, lengths, headers
            _ => {
                let msgs = lsp_session(&mut rng, &program, &program);
                let whole: Vec<u8> = msgs.iter().flat_map(|b| lsp_frame(b.as_bytes())).collect();
                mutate(&mut rng, &whole, &[], LSP_DICT)
            }
        };
        out.push((format!("mut{i}"), bytes));
    }
    out
}

/// The findings of `lsp_run` over `inputs`, each input kept under `target/fuzz-failures/lsp`.
fn lsp_findings(inputs: &[(String, Vec<u8>)], secs: u64) -> Vec<String> {
    let results = parallel(inputs, |(name, bytes)| lsp_run(bytes, secs).map(|why| (name.clone(), why)));
    let mut findings = vec![];
    for (name, why) in results.into_iter().flatten() {
        let idx = inputs.iter().position(|(n, _)| *n == name).unwrap();
        let keep = failures_dir("lsp").join(&name);
        let _ = std::fs::write(&keep, &inputs[idx].1);
        findings.push(format!("lsp `{name}`: {why} (kept as {})", keep.display()));
    }
    findings
}

#[test]
fn the_language_server_survives_mutated_sessions() {
    let iters = (env_num("SIQ_FUZZ_ITERS", 120) as usize / 3).max(8);
    let findings = lsp_findings(&lsp_inputs(iters), 120);
    assert!(findings.is_empty(), "{} findings:\n{}", findings.len(), findings.join("\n"));
}

/// Hostile framing and sizes: a length that is never met, a header without an end, nesting, a document with thousands of
/// diagnostics and of symbols (the time is bounded by the limit of the run).
fn lsp_hostile() -> Vec<(String, Vec<u8>)> {
    let mut v: Vec<(String, Vec<u8>)> = vec![];
    let tail = lsp_frame(b"{\"jsonrpc\":\"2.0\",\"id\":9,\"method\":\"shutdown\"}");
    for len in ["99999999999", "4611686018427387904", "9223372036854775807", "-5", "1e3", "abc", "", " 3 "] {
        let mut b = format!("Content-Length: {len}\r\n\r\n{{\"jsonrpc\":\"2.0\"}}").into_bytes();
        b.extend_from_slice(&tail);
        v.push((format!("length-{}", len.trim().replace('-', "m")), b));
    }
    // a message over the limit (16 MiB) is read and dropped, with an error answer, and the next one is still read
    let mut over = format!("Content-Length: {}\r\n\r\n", 17 << 20).into_bytes();
    over.extend(vec![b'x'; 17 << 20]);
    over.extend_from_slice(&tail);
    v.push(("over-the-limit".into(), over));
    v.push(("header-without-end".into(), vec![b'a'; 3 << 20]));
    v.push(("headers-many".into(), "X: y\r\n".repeat(300_000).into_bytes()));
    v.push(("no-length".into(), b"Content-Type: x\r\n\r\n{}".to_vec()));
    v.push(("nul-body".into(), lsp_frame(&[0; 100])));
    v.push(("bad-utf8-body".into(), lsp_frame(&[0xff, 0xfe, b'{', 0xc0, 0x80, 0xed, 0xa0, 0x80, 0xf8])));
    for n in [1000usize, 100_000] {
        v.push((format!("deep-array-{n}"), lsp_frame(format!("{}{}", "[".repeat(n), "]".repeat(n)).as_bytes())));
        v.push((format!("deep-object-{n}"), lsp_frame(format!("{}1{}", "{\"a\":".repeat(n), "}".repeat(n)).as_bytes())));
    }
    let open = |text: &str| {
        let mut b = lsp_frame(format!("{{\"jsonrpc\":\"2.0\",\"method\":\"textDocument/didOpen\",\"params\":{{\"textDocument\":{{\"uri\":\"file:///h/m.sq\",\"text\":{}}}}}}}", common::json::str(text)).as_bytes());
        b.extend(lsp_frame(b"{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"textDocument/documentSymbol\",\"params\":{\"textDocument\":{\"uri\":\"file:///h/m.sq\"}}}"));
        b.extend(lsp_frame(b"{\"jsonrpc\":\"2.0\",\"id\":3,\"method\":\"textDocument/completion\",\"params\":{\"textDocument\":{\"uri\":\"file:///h/m.sq\"},\"position\":{\"line\":1,\"character\":3}}}"));
        b.extend(lsp_frame(b"{\"jsonrpc\":\"2.0\",\"id\":4,\"method\":\"shutdown\"}"));
        b.extend(lsp_frame(b"{\"jsonrpc\":\"2.0\",\"method\":\"exit\"}"));
        b
    };
    // (a thousand undefined names: the checker's own search for a likeness to each is quadratic, 4,000 take 11 s)
    let errors: String = (0..1000).map(|i| format!("fn f{i}(){{\nundefined_{i}\n}}\n")).collect();
    v.push(("many-diagnostics".into(), open(&errors)));
    let fns: String = (0..3000).map(|i| format!("fn f{i}()->Int{{\n{i}\n}}\n")).collect();
    v.push(("many-symbols".into(), open(&fns)));
    v.push(("one-long-line".into(), open(&format!("fn main(){{\nlet x=1{}\n}}\n", "+1".repeat(20_000)))));
    v.push(("deep-parens".into(), open(&format!("fn main(){{\nlet x={}1{}\n}}\n", "(".repeat(30_000), ")".repeat(30_000)))));
    v
}

#[test]
fn the_language_server_survives_hostile_input() {
    let big = std::env::var_os("SIQ_FUZZ_BIG").is_some_and(|v| !v.is_empty());
    let inputs: Vec<(String, Vec<u8>)> = lsp_hostile().into_iter().filter(|(n, b)| big || b.len() < (2 << 20) || n.starts_with("header")).collect();
    let findings = lsp_findings(&inputs, 120);
    assert!(findings.is_empty(), "{} findings:\n{}", findings.len(), findings.join("\n"));
}

// ------------------------------------------------------------------------------ manifest and lock file

const MANIFEST: &str = "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2027\"\n\n[caps]\nallow = [\"io\", \"fs\"]\n\n[deps]\nlib = { path = \"../lib\", caps = [\"io\"] }\nother = { path = \"../other\", version = \"1.2\" }\n";
const LIB_MANIFEST: &str = "[package]\nname = \"lib\"\nversion = \"1.2.3\"\nedition = \"2027\"\n";
const OTHER_MANIFEST: &str = "[package]\nname = \"other\"\nversion = \"1.2.0\"\nedition = \"2027\"\n";

const MANIFEST_DICT: &[&str] = &[
    "[package]", "[caps]", "[deps]", "[", "]", "{", "}", "=", ",", "\"", "\\", "\\n", "\\\"", "#", "\n", "\r\n", " ", "name", "version", "edition", "path", "caps", "allow", "\"io\"", "\"net\"", "\"fs\"", "\"2027\"", "\"1.2.3\"", "\"..\"", "\"../lib\"", "\"../../..\"", "true", "false", "99999999999999999999", "-1", "[[[[[[", "{a={a={a=", "é", "\0", "dep ", "api ", "\t",
];

/// A package directory (made once per thread, the manifest and lock rewritten for each input): the manifest text, a sources
/// file, the two dependencies beside it, and the lock text when given.
fn package_dir(root: &Path, manifest: &[u8], lock: Option<&[u8]>) -> PathBuf {
    let app = root.join("app");
    if !app.join("src/main.sq").exists() {
        std::fs::create_dir_all(app.join("src")).unwrap();
        std::fs::create_dir_all(root.join("lib/src")).unwrap();
        std::fs::create_dir_all(root.join("other/src")).unwrap();
        std::fs::write(app.join("src/main.sq"), "fn main(){\n}\n").unwrap();
        std::fs::write(root.join("lib/siq.toml"), LIB_MANIFEST).unwrap();
        std::fs::write(root.join("lib/src/lib.sq"), "pub fn one()->Int{\n1\n}\n").unwrap();
        std::fs::write(root.join("other/siq.toml"), OTHER_MANIFEST).unwrap();
        std::fs::write(root.join("other/src/lib.sq"), "pub fn two()->Int{\n2\n}\n").unwrap();
    }
    std::fs::write(app.join("siq.toml"), manifest).unwrap();
    match lock {
        Some(l) => std::fs::write(app.join("siq.lock"), l).unwrap(),
        None => {
            let _ = std::fs::remove_file(app.join("siq.lock"));
        }
    }
    app
}

/// What is wrong with how `siq` ended in `dir`, if anything: a trap or a hang; status 0, 1 and 2 are answers.
fn package_run(dir: &Path, args: &[&str], secs: u64) -> Option<String> {
    let mut cmd = Command::new(siq());
    cmd.args(args).current_dir(dir);
    let o = run_limited(cmd, secs);
    is_failure(&o).then(|| format!("`siq {}`: {}", args.join(" "), describe(&o)))
}

fn package_inputs(iters: usize) -> Vec<(String, Vec<u8>, Option<Vec<u8>>)> {
    let mut rng = Rng::new(env_num("SIQ_FUZZ_SEED", 1) ^ 0x70d);
    let manifests: Vec<Vec<u8>> = vec![MANIFEST.as_bytes().to_vec(), LIB_MANIFEST.as_bytes().to_vec(), b"[package]\nname = \"a\"\nversion = \"0.0.1\"\nedition = \"2027\"\n[deps]\nx = \"1\"\ny = { version = \"1.2.3\" }\n".to_vec()];
    // A lock file as `siq lock --release` writes it: the dependencies by content and the API promised.
    let lock = b"dep lib 1.2.3 0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef\ndep other 1.2.0 fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210\napi 0.1.0\nmain: fn main()\t()\nlib: pub fn one\t()->Int\n".to_vec();
    let locks = vec![lock.clone(), b"api 1.0.0\n".to_vec(), b"# a comment\n\ndep a 1.0.0 abc\n".to_vec()];
    let mut out: Vec<(String, Vec<u8>, Option<Vec<u8>>)> = vec![];
    for f in files_in(&tests_dir().join("fuzz/corpus/package")) {
        let name = f.file_name().unwrap().to_string_lossy().to_string();
        let bytes = std::fs::read(&f).unwrap();
        if name.ends_with(".lock") {
            out.push((format!("corpus-{name}"), MANIFEST.as_bytes().to_vec(), Some(bytes)));
        } else {
            out.push((format!("corpus-{name}"), bytes, None));
        }
    }
    for i in 0..iters {
        if i % 2 == 0 {
            let base = rng.pick(&manifests).clone();
            let m = mutate(&mut rng, &base, &manifests, MANIFEST_DICT);
            out.push((format!("manifest{i}"), m, None));
        } else {
            let base = rng.pick(&locks).clone();
            let l = mutate(&mut rng, &base, &locks, MANIFEST_DICT);
            out.push((format!("lock{i}"), MANIFEST.as_bytes().to_vec(), Some(l)));
        }
    }
    out
}

fn package_findings(inputs: &[(String, Vec<u8>, Option<Vec<u8>>)], secs: u64) -> Vec<String> {
    let results = parallel(inputs, |(name, manifest, lock)| {
        thread_local! {
            static ROOT: PathBuf = scratch("fuzzpkg");
        }
        let root = ROOT.with(|r| r.clone());
        let app = package_dir(&root, manifest, lock.as_deref());
        // `check` reads the manifest, `lock` and `semver` read and write the lock; the second `check` reads what `lock` wrote
        let mut why = None;
        for args in [&["check"][..], &["lock"], &["semver"], &["check"]] {
            if let Some(w) = package_run(&app, args, secs) {
                why = Some(w);
                break;
            }
        }
        why.map(|w| (name.clone(), w))
    });
    let mut findings = vec![];
    for (name, why) in results.into_iter().flatten() {
        let (_, m, l) = inputs.iter().find(|(n, _, _)| *n == name).unwrap();
        let keep = failures_dir("package").join(&name);
        let _ = std::fs::write(keep.with_extension("toml"), m);
        if let Some(l) = l {
            let _ = std::fs::write(keep.with_extension("lock"), l);
        }
        findings.push(format!("package `{name}`: {why} (kept as {}.toml)", keep.display()));
    }
    findings
}

#[test]
fn the_manifest_and_lock_readers_survive_mutated_files() {
    let iters = (env_num("SIQ_FUZZ_ITERS", 120) as usize / 2).max(8);
    let findings = package_findings(&package_inputs(iters), 120);
    assert!(findings.is_empty(), "{} findings:\n{}", findings.len(), findings.join("\n"));
}

/// Hostile manifests and locks: nesting, many keys, long values, a lock with a hundred thousand records.
fn package_hostile() -> Vec<(String, Vec<u8>, Option<Vec<u8>>)> {
    let head = "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2027\"\n";
    let mut v: Vec<(String, Vec<u8>, Option<Vec<u8>>)> = vec![];
    for n in [1000usize, 100_000] {
        v.push((format!("deep-array-{n}"), format!("{head}[deps]\nx = {}1{}\n", "[".repeat(n), "]".repeat(n)).into_bytes(), None));
        v.push((format!("deep-table-{n}"), format!("{head}[deps]\nx = {}1{}\n", "{a=".repeat(n), "}".repeat(n)).into_bytes(), None));
    }
    let keys: String = (0..20_000).map(|i| format!("k{i} = {i}\n")).collect();
    v.push(("many-keys".into(), format!("{head}[caps]\n{keys}").into_bytes(), None));
    let deps: String = (0..5_000).map(|i| format!("d{i} = {{ path = \"../d{i}\" }}\n")).collect();
    v.push(("many-deps".into(), format!("{head}[deps]\n{deps}").into_bytes(), None));
    v.push(("long-string".into(), format!("{head}[caps]\nallow = [\"{}\"]\n", "x".repeat(3 << 20)).into_bytes(), None));
    v.push(("many-lines".into(), format!("{head}{}", "# c\n".repeat(500_000)).into_bytes(), None));
    v.push(("many-tables".into(), format!("{head}{}", (0..20_000).map(|i| format!("[t{i}]\n")).collect::<String>()).into_bytes(), None));
    let api: String = (0..100_000).map(|i| format!("m{i}: fn f{i}\t()->Int\n")).collect();
    v.push(("lock-many-api".into(), MANIFEST.as_bytes().to_vec(), Some(format!("api 1.0.0\n{api}").into_bytes())));
    let deplines: String = (0..100_000).map(|i| format!("dep d{i} 1.0.0 {i:064x}\n")).collect();
    v.push(("lock-many-deps".into(), MANIFEST.as_bytes().to_vec(), Some(deplines.into_bytes())));
    v.push(("lock-long-line".into(), MANIFEST.as_bytes().to_vec(), Some(format!("api 1.0.0\n{}\t{}\n", "k".repeat(2 << 20), "v".repeat(2 << 20)).into_bytes())));
    v
}

#[test]
fn the_manifest_and_lock_readers_survive_hostile_files() {
    // Every one of these took seconds to minutes or ended in a trap before 6.3c3; now each is a fraction of a second.
    let findings = package_findings(&package_hostile(), 60);
    assert!(findings.is_empty(), "{} findings:\n{}", findings.len(), findings.join("\n"));
}

/// A package that reaches the same dependencies by many paths: level `i` of the packages holds two, each depending on both
/// of level `i+1`, so the number of paths doubles with every level (the resolver must not walk each of them).
#[test]
fn a_diamond_of_dependencies_is_resolved_in_linear_time() {
    let root = scratch("fuzzdiamond");
    let levels = 24;
    let manifest = |name: &str, deps: &[String]| {
        let mut m = format!("[package]\nname = \"{name}\"\nversion = \"1.0.0\"\nedition = \"2027\"\n");
        if !deps.is_empty() {
            m.push_str("\n[deps]\n");
            for d in deps {
                m.push_str(&format!("{d} = {{ path = \"../{d}\" }}\n"));
            }
        }
        m
    };
    for level in 0..=levels {
        for side in ["a", "b"] {
            let name = format!("p{level}{side}");
            let deps: Vec<String> = if level < levels { vec![format!("p{}a", level + 1), format!("p{}b", level + 1)] } else { vec![] };
            let dir = root.join(&name);
            std::fs::create_dir_all(dir.join("src")).unwrap();
            std::fs::write(dir.join("siq.toml"), manifest(&name, &deps)).unwrap();
            std::fs::write(dir.join("src/lib.sq"), "pub fn one()->Int{\n1\n}\n").unwrap();
        }
    }
    let app = root.join("app");
    std::fs::create_dir_all(app.join("src")).unwrap();
    std::fs::write(app.join("siq.toml"), manifest("app", &["p0a".to_string(), "p0b".to_string()])).unwrap();
    std::fs::write(app.join("src/main.sq"), "fn main(){\n}\n").unwrap();
    let why = package_run(&app, &["check"], 60);
    let _ = std::fs::remove_dir_all(&root);
    assert!(why.is_none(), "{}", why.unwrap_or_default());
}

/// The answers, not only the absence of a crash: what 6.3c3 found ends as these.
#[test]
fn hostile_manifests_locks_and_messages_end_in_an_answer() {
    use std::time::Instant;
    let root = scratch("fuzzanswers");
    let head = "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2027\"\n";
    let run = |manifest: &str, lock: Option<&str>, args: &[&str]| {
        let app = package_dir(&root, manifest.as_bytes(), lock.map(|l| l.as_bytes()));
        let started = Instant::now();
        let o = common::siq_in(&app, args);
        (o, started.elapsed().as_secs_f64())
    };
    // arrays and tables inside one another: a refusal at 64 levels (100,000 of them were a stack overflow)
    for open_close in [("[", "]"), ("{a=", "}")] {
        let nested = format!("{head}[deps]\nx = {}1{}\n", open_close.0.repeat(100_000), open_close.1.repeat(100_000));
        let (o, _) = run(&nested, None, &["check"]);
        assert_eq!(o.status, 2, "{}{}", o.stdout, o.stderr);
        assert!(o.stderr.contains("nested more than 64 levels"), "{}", o.stderr);
    }
    // sixty levels are still read
    let sixty = format!("{head}[deps]\nx = {}1{}\n", "[".repeat(60), "]".repeat(60));
    let (o, _) = run(&sixty, None, &["check"]);
    assert!(o.stderr.contains("must be a version string or a table"), "{}", o.stderr);
    // a lock file of 100,000 records is read in a fraction of a second, not in a minute (the baseline was copied per record)
    let api: String = (0..100_000).map(|i| format!("m{i}: fn f{i}\t()->Int\n")).collect();
    let (o, secs) = run(head, Some(&format!("api 1.0.0\n{api}")), &["semver"]);
    assert_eq!(o.status, 1, "{}{}", o.stdout, o.stderr);
    assert!(o.stderr.contains("the public API changed since 1.0.0"), "{}", o.stderr);
    assert!(secs < 20.0, "semver took {secs} s");
    // so is a manifest of 40,000 keys (a search through the earlier ones for each was quadratic: 13 s)
    let keys: String = (0..40_000).map(|i| format!("k{i} = {i}\n")).collect();
    let (o, secs) = run(&format!("{head}[caps]\n{keys}"), None, &["check"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert!(secs < 8.0, "check took {secs} s");
    // a key given twice is still refused, in a table and at the top
    let (o, _) = run(&format!("{head}[caps]\na = 1\nb = 2\na = 3\n"), None, &["check"]);
    assert!(o.stderr.contains("line 8: `a` is set twice"), "{}", o.stderr);
    let (o, _) = run(&format!("{head}[caps]\nallow = []\n[caps]\n"), None, &["check"]);
    assert!(o.stderr.contains("appears twice"), "{}", o.stderr);
    let _ = std::fs::remove_dir_all(&root);
}

/// The server's answers to messages that are not what it expects: an error value each, and it goes on.
#[test]
fn the_language_server_answers_what_it_cannot_read_with_an_error() {
    let ask = |input: Vec<u8>| -> (i32, String) {
        let dir = scratch("fuzzlspanswer");
        std::fs::write(dir.join("in"), &input).unwrap();
        let mut cmd = Command::new(siq());
        cmd.arg("lsp").stdin(std::fs::File::open(dir.join("in")).unwrap());
        let o = run_limited(cmd, 60);
        let _ = std::fs::remove_dir_all(&dir);
        (o.status, o.stdout)
    };
    let shutdown = [
        lsp_frame(b"{\"jsonrpc\":\"2.0\",\"id\":0,\"method\":\"initialize\",\"params\":{}}"),
        lsp_frame(b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"shutdown\"}"),
        lsp_frame(b"{\"jsonrpc\":\"2.0\",\"method\":\"exit\"}"),
    ]
    .concat();
    // a body that is not JSON (its first character has two bytes: reading it as JSON sliced the text inside the character)
    let mut input = lsp_frame("é€".as_bytes());
    input.extend(&shutdown);
    let (status, out) = ask(input);
    assert_eq!(status, 0, "{out}");
    assert!(out.contains("-32700") && out.contains("\"result\":null"), "{out}");
    // a body that is not UTF-8
    let mut input = lsp_frame(&[0x80, 0xf8]);
    input.extend(&shutdown);
    let (status, out) = ask(input);
    assert_eq!(status, 0, "{out}");
    assert!(out.contains("-32700"), "{out}");
    // a message over the limit is refused and the next one answered
    let mut input = format!("Content-Length: {}\r\n\r\n", 17 << 20).into_bytes();
    input.extend(vec![b'x'; 17 << 20]);
    input.extend(&shutdown);
    let (status, out) = ask(input);
    assert_eq!(status, 0, "{}", out.chars().take(300).collect::<String>());
    assert!(out.contains("-32600") && out.contains("message too large") && out.contains("\"result\":null"), "{out}");
    // a length that is never met ends at the end of the input
    let (status, _) = ask(b"Content-Length: 99999999999\r\n\r\n{}".to_vec());
    assert_eq!(status, 1);
}
