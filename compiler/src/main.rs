//! `siq` — the Siqod toolchain.

use siqod::diag::{self, Diag};
use siqod::driver;
use siqod::interp::{self, Interp};
use siqod::json;
use siqod::lower::Options;
use siqod::parser;
use siqod::source::SourceFile;
use std::process::ExitCode;

const HELP: &str = "siq — Siqod toolchain

USAGE:
    siq new <name>                    Create a package in a new directory
    siq lock [--release]              Pin dependencies in siq.lock (--release: also record the public API)
    siq semver                        Check the version against the API recorded by `lock --release`
    siq check [--json|--brief] [file.sq...]
                                      Check files and report diagnostics (--brief: one line each)
    siq build [file.sq] [-o out] [--target windows|linux|linux-arm64|macos|freestanding|wasm] [--check-leaks] [-g]
                                      Compile to a native executable (default: host;
                                      -g: with debug information for debuggers)
    (build, run, test, sir, code) [--no-opt | --opt=fold,params,branch,cfg,dce,sroa,inline,loop,pure,memo]
                                      Turn the SIR optimizer off, or run only some passes
    siq run [file.sq] [-- args...]    Run `main` on the interpreter
    siq test [--json] [file.sq...]    Run the tests of each file

Without a file, commands work on the package around the current directory
(the directory with `siq.toml`; its program starts at `src/main.sq`).
    siq fmt [--check] <file.sq>...    Format files in place (--check: only report)
    siq fix [--all] [--dry-run] <file.sq>...
                                      Apply safe fixes (--all: also guesses)
    siq ctx <file.sq> <symbol>        Signatures and docs needed to use a symbol
    siq api <file.sq | std.module>    Public API without bodies
    siq query type <file.sq:line:col> Type of the expression at a position
    siq query callers <file.sq> <fn>  Uses of a function or `Type.method`
    siq lsp                           Language server on standard input and output
    siq sir <file.sq>                 Print the intermediate representation
    siq code <file.sq>                Print the machine code of plain functions
    siq parse <file.sq>               Print the syntax tree
    siq explain <CODE>                Explain a diagnostic code (e.g. E0430)
    siq version                       Print the version
";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(cmd) = args.first() else {
        print!("{HELP}");
        return ExitCode::SUCCESS;
    };
    let rest = &args[1..];
    BRIEF.store(rest.iter().take_while(|a| *a != "--").any(|a| a == "--brief"), std::sync::atomic::Ordering::Relaxed);
    match cmd.as_str() {
        "check" => check(rest),
        "build" => build(rest),
        "run" => run(rest),
        "fmt" => fmt_cmd(rest),
        "lsp" => lsp_cmd(),
        "new" => new_cmd(rest),
        "lock" => lock_cmd(rest),
        "semver" => semver_cmd(),
        "fix" => fix_cmd(rest),
        "ctx" => ctx_cmd(rest),
        "api" => api_cmd(rest),
        "query" => query_cmd(rest),
        "test" => test(rest),
        "sir" => sir_cmd(rest),
        "code" => code_cmd(rest),
        "parse" => parse_cmd(rest),
        "lex" => lex_cmd(rest),
        "resolve" => resolve_cmd(rest),
        "types" => types_cmd(rest),
        "typeck" => typeck_cmd(rest),
        "effects" => effects_cmd(rest),
        "ownership" => ownership_cmd(rest),
        "explain" => explain(rest),
        "version" | "--version" | "-V" => {
            println!("siq {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        "help" | "--help" | "-h" => {
            print!("{HELP}");
            ExitCode::SUCCESS
        }
        other => {
            eprintln!("error: unknown command `{other}`\n\n{HELP}");
            ExitCode::from(2)
        }
    }
}

/// The compiler options of a command: `--no-opt` turns the optimizer off, `--opt=PASSES` runs only the
/// named passes (`fold,params,branch,cfg,dce`).
fn options(args: &[String]) -> Result<Options, ExitCode> {
    options_with(args, siqod::opt::ALL)
}

/// `options` for the interpreter commands: without inlining, so a trap still names the functions it passed through.
fn interpreter_options(args: &[String]) -> Result<Options, ExitCode> {
    options_with(args, siqod::opt::ALL & !siqod::opt::INLINE)
}

fn options_with(args: &[String], default: u32) -> Result<Options, ExitCode> {
    let args = match args.iter().position(|a| a == "--") {
        Some(i) => &args[..i],
        None => args,
    };
    let mut o = Options { opt: default, ..Options::default() };
    for a in args {
        if a == "--no-opt" {
            o.opt = 0;
        } else if let Some(list) = a.strip_prefix("--opt=") {
            o.opt = siqod::opt::parse_passes(list).map_err(|e| {
                eprintln!("error: {e}");
                ExitCode::from(2)
            })?;
        }
    }
    Ok(o)
}

/// The package around the current directory, if there is one.
fn current_package() -> Result<Option<siqod::manifest::Package>, ExitCode> {
    let dir = std::env::current_dir().map_err(|e| {
        eprintln!("error: cannot read the current directory: {e}");
        ExitCode::from(2)
    })?;
    siqod::manifest::Package::find(&dir).map_err(|e| {
        eprintln!("error: {e}");
        ExitCode::from(2)
    })
}

/// The files a command works on: those named, or else the package's program.
fn inputs(args: &[String]) -> Result<Vec<String>, ExitCode> {
    let named: Vec<String> = files(args).into_iter().cloned().collect();
    if !named.is_empty() {
        return Ok(named);
    }
    match current_package()? {
        Some(p) => Ok(vec![p.main_file().to_string_lossy().into_owned()]),
        None => {
            eprintln!("error: no input files, and no `siq.toml` in this directory or above");
            Err(ExitCode::from(2))
        }
    }
}

/// Like `inputs`, but a package means every source file under `src`.
fn sources(args: &[String]) -> Result<Vec<String>, ExitCode> {
    let named: Vec<String> = files(args).into_iter().cloned().collect();
    if !named.is_empty() {
        return Ok(named);
    }
    match current_package()? {
        Some(p) => Ok(p.sources().into_iter().map(|f| f.to_string_lossy().into_owned()).collect()),
        None => {
            eprintln!("error: no input files, and no `siq.toml` in this directory or above");
            Err(ExitCode::from(2))
        }
    }
}

fn lock_cmd(args: &[String]) -> ExitCode {
    let Some(package) = (match current_package() {
        Ok(p) => p,
        Err(c) => return c,
    }) else {
        eprintln!("error: no `siq.toml` in this directory or above");
        return ExitCode::from(2);
    };
    let result = package.resolve_deps().and_then(|resolved| {
        let mut lock = siqod::lock::read(&package.root)?.unwrap_or_default();
        lock.deps = siqod::lock::current_deps(&resolved);
        if args.iter().any(|a| a == "--release") {
            lock.api = Some(siqod::lock::Baseline { version: package.manifest.version.clone(), items: siqod::lock::api_items(&package) });
        }
        siqod::lock::write(&package.root, &lock)?;
        Ok((lock.deps.len(), lock.api.as_ref().map(|b| b.items.len())))
    });
    match result {
        Ok((deps, api)) => {
            println!("wrote {}: {deps} dependencies{}", siqod::lock::LOCK, api.map_or(String::new(), |n| format!(", {n} public items at version {}", package.manifest.version)));
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::from(2)
        }
    }
}

fn semver_cmd() -> ExitCode {
    let Some(package) = (match current_package() {
        Ok(p) => p,
        Err(c) => return c,
    }) else {
        eprintln!("error: no `siq.toml` in this directory or above");
        return ExitCode::from(2);
    };
    let verdict = siqod::lock::read(&package.root).and_then(|l| l.ok_or_else(|| format!("no {}; run `siq lock --release` at a release", siqod::lock::LOCK))).and_then(|l| siqod::lock::semver(&package, &l));
    match verdict {
        Ok(msg) => {
            println!("ok: {msg}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

fn new_cmd(args: &[String]) -> ExitCode {
    let [name] = args else {
        eprintln!("usage: siq new <name>");
        return ExitCode::from(2);
    };
    let dir = std::path::Path::new(name);
    let leaf = dir.file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned());
    if dir.exists() {
        eprintln!("error: `{name}` already exists");
        return ExitCode::FAILURE;
    }
    // The manifest is written last, so a name it rejects creates nothing.
    let files = siqod::manifest::template(&leaf);
    if let Err(e) = siqod::manifest::Manifest::parse(&files[0].1) {
        eprintln!("error: {e}");
        return ExitCode::FAILURE;
    }
    for (path, text) in &files {
        let at = dir.join(path);
        if let Some(parent) = at.parent()
            && let Err(e) = std::fs::create_dir_all(parent)
        {
            eprintln!("error: cannot create `{}`: {e}", parent.display());
            return ExitCode::FAILURE;
        }
        if let Err(e) = std::fs::write(&at, text) {
            eprintln!("error: cannot write `{}`: {e}", at.display());
            return ExitCode::FAILURE;
        }
    }
    println!("created package `{leaf}` in {name}");
    ExitCode::SUCCESS
}

/// The package a source file belongs to: the one whose `src` directory holds it.
fn package_of(path: &str) -> Option<siqod::manifest::Package> {
    let abs = std::fs::canonicalize(path).ok()?;
    let package = siqod::manifest::Package::find(abs.parent()?).ok()??;
    let src = std::fs::canonicalize(package.root.join("src")).ok()?;
    abs.starts_with(src).then_some(package)
}

/// A file as a program: its package modules come with it. Formatting and fixing
/// work on one file at a time and use `load_plain`.
fn load(path: &str) -> Result<SourceFile, ExitCode> {
    // `std.<module>` names a library module: its tests (`siq test std.net`).
    if let Some(name) = path.strip_prefix("std.")
        && !std::path::Path::new(path).exists()
        && let Some(f) = siqod::stdlib::test_program(name)
    {
        return Ok(f);
    }
    let plain = load_plain(path)?;
    match package_of(path) {
        Some(package) => {
            let deps = package.resolve_deps().and_then(|d| siqod::lock::verify(&package, &d).map(|()| d)).map_err(|e| {
                eprintln!("error: {e}");
                ExitCode::from(2)
            })?;
            Ok(siqod::program::load(&package, &deps, &plain.name, &plain.text))
        }
        None => Ok(plain),
    }
}

fn load_plain(path: &str) -> Result<SourceFile, ExitCode> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(SourceFile::new(path.replace('\\', "/"), text)),
        Err(e) => {
            eprintln!("error: cannot read `{path}`: {e}");
            Err(ExitCode::from(2))
        }
    }
}

fn files(args: &[String]) -> Vec<&String> {
    args.iter().filter(|a| !a.starts_with("--")).collect()
}

/// Set by `--brief`: diagnostics as one line each.
static BRIEF: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn report(diags: &mut [Diag], file: &SourceFile) {
    diags.sort_by_key(|d| d.span.lo);
    if !diags.is_empty() {
        if BRIEF.load(std::sync::atomic::Ordering::Relaxed) {
            eprint!("{}", diag::render_brief(diags, file));
        } else {
            eprint!("{}", diag::render_human(diags, file));
        }
    }
}

fn check(args: &[String]) -> ExitCode {
    let as_json = args.iter().any(|a| a == "--json");
    let paths = match inputs(args) {
        Ok(p) => p,
        Err(c) => return c,
    };
    let mut failed = false;
    let mut outputs = vec![];
    for path in paths {
        let file = match load(&path) {
            Ok(f) => f,
            Err(c) => return c,
        };
        let mut diags: Vec<Diag> = vec![];
        driver::check(&file, &mut diags);
        diags.sort_by_key(|d| d.span.lo);
        failed |= diag::has_errors(&diags);
        if as_json {
            outputs.push(diag::render_json(&diags, &file));
        } else {
            report(&mut diags, &file);
        }
    }
    if as_json {
        println!("[{}]", outputs.join(","));
    } else if !failed {
        eprintln!("ok");
    }
    if failed { ExitCode::FAILURE } else { ExitCode::SUCCESS }
}

fn build(args: &[String]) -> ExitCode {
    let value_of = |flag: &str| args.iter().position(|a| a == flag).and_then(|i| args.get(i + 1)).cloned();
    use siqod::codegen::Target;
    let target = match value_of("--target").as_deref() {
        Some(t) => match Target::parse(t) {
            Some(t) => t,
            None => {
                eprintln!("error: unknown target `{t}`; expected `windows`, `linux`, `linux-arm64`, `macos`, `freestanding` or `wasm`");
                return ExitCode::from(2);
            }
        },
        None => Target::host(),
    };
    let linux = target != Target::Windows;
    let positional: Vec<&String> = args.iter().enumerate().filter(|(i, a)| !a.starts_with('-') && (*i == 0 || !matches!(args[i - 1].as_str(), "-o" | "--target"))).map(|(_, a)| a).collect();
    let package = if positional.is_empty() {
        match current_package() {
            Ok(p) => p,
            Err(c) => return c,
        }
    } else {
        None
    };
    let path = match (positional.first(), &package) {
        (Some(p), _) => p.to_string(),
        (None, Some(pkg)) => pkg.main_file().to_string_lossy().into_owned(),
        (None, None) => {
            eprintln!("error: no input file, and no `siq.toml` in this directory or above");
            return ExitCode::from(2);
        }
    };
    let out = match args.iter().position(|a| a == "-o") {
        Some(i) => match args.get(i + 1) {
            Some(o) => o.clone(),
            None => {
                eprintln!("error: `-o` needs a file name");
                return ExitCode::from(2);
            }
        },
        // A package builds into its `target` directory, named after the package.
        None => match &package {
            Some(pkg) => {
                let _ = std::fs::create_dir_all(pkg.target_dir());
                let ext = if target == Target::Wasm { ".wasm" } else if linux { "" } else { ".exe" };
                pkg.target_dir().join(format!("{}{ext}", pkg.manifest.name)).to_string_lossy().into_owned()
            }
            None => std::path::Path::new(&path).with_extension(if target == Target::Wasm { "wasm" } else if linux { "" } else { "exe" }).to_string_lossy().into_owned(),
        },
    };
    let file = match load(&path) {
        Ok(f) => f,
        Err(c) => return c,
    };
    let opts = match options(args) {
        Ok(o) => o,
        Err(c) => return c,
    };
    let mut diags = vec![];
    let built = driver::build(&file, &mut diags, opts);
    report(&mut diags, &file);
    let Some((prog, mut cx)) = built else { return ExitCode::FAILURE };
    let opts = siqod::runtime::RuntimeOptions { check_leaks: args.iter().any(|a| a == "--check-leaks"), debug: args.iter().any(|a| a == "-g") };
    // On Windows the debug information is a program database next to the executable.
    let pdb = (target == Target::Windows && opts.debug).then(|| std::path::Path::new(&out).with_extension("pdb"));
    let image = match &pdb {
        Some(p) => siqod::pe::build_exe_and_pdb(&prog, &mut cx, opts, &p.file_name().unwrap().to_string_lossy()).map(|(exe, db)| (exe, Some(db))),
        None => siqod::codegen::executable(&prog, &mut cx, target, opts).map(|b| (b, None)),
    };
    match image {
        Ok((bytes, db)) => match write_executable(&out, &bytes) {
            Ok(()) => {
                eprintln!("wrote {out} ({} bytes)", bytes.len());
                if let (Some(p), Some(db)) = (&pdb, db) {
                    if let Err(e) = std::fs::write(p, &db) {
                        eprintln!("error: cannot write `{}`: {e}", p.display());
                        return ExitCode::FAILURE;
                    }
                    eprintln!("wrote {} ({} bytes)", p.display(), db.len());
                }
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("error: cannot write `{out}`: {e}");
                ExitCode::FAILURE
            }
        },
        Err(errs) => {
            for e in errs {
                // A diagnostic with a code carries its own head (`error[E0218]: ...`).
                if e.starts_with("error[") {
                    eprintln!("{e}");
                } else {
                    eprintln!("error: {e}");
                }
            }
            ExitCode::FAILURE
        }
    }
}

fn run(args: &[String]) -> ExitCode {
    let args_all = args.to_vec();
    // Arguments after `--` belong to the program.
    let (args, program_args) = match args.iter().position(|a| a == "--") {
        Some(i) => (&args[..i], args[i + 1..].to_vec()),
        None => (args, vec![]),
    };
    let path = match inputs(args) {
        Ok(p) => p[0].clone(),
        Err(c) => return c,
    };
    let file = match load(&path) {
        Ok(f) => f,
        Err(c) => return c,
    };
    let opts = match interpreter_options(&args_all) {
        Ok(o) => o,
        Err(c) => return c,
    };
    driver::with_big_stack(move || {
        let mut diags = vec![];
        let built = driver::build(&file, &mut diags, opts);
        report(&mut diags, &file);
        let Some((prog, cx)) = built else { return ExitCode::FAILURE };
        let Some(main) = prog.main else {
            eprintln!("error: `{path}` has no `fn main`");
            return ExitCode::FAILURE;
        };
        let mut it = Interp::new(&prog, &cx);
        it.echo = true;
        it.args = program_args;
        match it.call(main, vec![]) {
            Ok(_) => ExitCode::SUCCESS,
            Err(t) => {
                eprintln!("error: {}\n  in {}", t.msg, t.trace.join("\n  in "));
                ExitCode::from(101)
            }
        }
    })
}

fn test(args: &[String]) -> ExitCode {
    let as_json = args.iter().any(|a| a == "--json");
    let paths = match inputs(args) {
        Ok(p) => p,
        Err(c) => return c,
    };
    let opts = match interpreter_options(args) {
        Ok(o) => o,
        Err(c) => return c,
    };
    driver::with_big_stack(move || {
        let (mut passed, mut failed) = (0, 0);
        let mut json_out = vec![];
        for path in &paths {
            let file = match load(path) {
                Ok(f) => f,
                Err(c) => return c,
            };
            let mut diags = vec![];
            let built = driver::build(&file, &mut diags, opts);
            report(&mut diags, &file);
            let Some((prog, cx)) = built else {
                failed += 1;
                continue;
            };
            for t in interp::run_tests(&prog, &cx) {
                let ok = t.result.is_ok();
                if ok {
                    passed += 1;
                } else {
                    failed += 1;
                }
                if as_json {
                    let err = match &t.result {
                        Ok(()) => "null".to_string(),
                        Err(e) => json::str(&e.msg),
                    };
                    let cases = t.cases.map_or(String::new(), |n| format!(",\"cases\":{n}"));
                    json_out.push(format!(
                        "{{\"file\":{},\"test\":{},\"ok\":{ok},\"micros\":{}{cases},\"error\":{err}}}",
                        json::str(&file.name),
                        json::str(&t.name),
                        t.micros
                    ));
                } else {
                    let cases = t.cases.map_or(String::new(), |n| format!("{n} cases, "));
                    match &t.result {
                        Ok(()) => println!("ok    {} \"{}\" ({cases}{} us)", file.name, t.name, t.micros),
                        Err(e) => println!("FAIL  {} \"{}\": {}", file.name, t.name, e.msg),
                    }
                }
            }
        }
        if as_json {
            println!("{{\"passed\":{passed},\"failed\":{failed},\"tests\":[{}]}}", json_out.join(","));
        } else {
            println!("\n{passed} passed, {failed} failed");
        }
        if failed > 0 { ExitCode::FAILURE } else { ExitCode::SUCCESS }
    })
}

fn fmt_cmd(args: &[String]) -> ExitCode {
    let check = args.iter().any(|a| a == "--check");
    let paths = match sources(args) {
        Ok(p) => p,
        Err(c) => return c,
    };
    let mut status = ExitCode::SUCCESS;
    for path in &paths {
        let file = match load_plain(path) {
            Ok(f) => f,
            Err(c) => return c,
        };
        let Some(out) = siqod::fmt::format(&file.text) else {
            eprintln!("error: `{path}` has syntax errors; run `siq check` first");
            status = ExitCode::FAILURE;
            continue;
        };
        if out == file.text {
            continue;
        }
        if check {
            println!("would reformat {path}");
            status = ExitCode::FAILURE;
        } else if let Err(e) = std::fs::write(path, &out) {
            eprintln!("error: cannot write `{path}`: {e}");
            return ExitCode::from(2);
        } else {
            println!("formatted {path}");
        }
    }
    status
}

fn fix_cmd(args: &[String]) -> ExitCode {
    let all = args.iter().any(|a| a == "--all");
    let dry = args.iter().any(|a| a == "--dry-run");
    let paths = match sources(args) {
        Ok(p) => p,
        Err(c) => return c,
    };
    let mut status = ExitCode::SUCCESS;
    for path in &paths {
        let file = match load_plain(path) {
            Ok(f) => f,
            Err(c) => return c,
        };
        let r = siqod::tools::fix(&file, all);
        if dry {
            print!("{}", r.text);
        } else if r.applied > 0
            && let Err(e) = std::fs::write(path, &r.text)
        {
            eprintln!("error: cannot write `{path}`: {e}");
            return ExitCode::from(2);
        }
        let errors = r.remaining.iter().filter(|d| d.severity == siqod::diag::Severity::Error).count();
        eprintln!("{path}: {} fix{} applied, {errors} error{} left", r.applied, if r.applied == 1 { "" } else { "es" }, if errors == 1 { "" } else { "s" });
        if errors > 0 {
            status = ExitCode::FAILURE;
        }
    }
    status
}

/// Check a file for the query commands; reports syntax errors.
fn project(path: &str) -> Result<(SourceFile, siqod::tools::Project), ExitCode> {
    let file = load(path)?;
    match siqod::tools::Project::load(&file) {
        Ok(p) => Ok((file, p)),
        Err(mut diags) => {
            report(&mut diags, &file);
            Err(ExitCode::FAILURE)
        }
    }
}

fn ctx_cmd(args: &[String]) -> ExitCode {
    let [path, symbol] = args else {
        eprintln!("usage: siq ctx <file.sq> <symbol>");
        return ExitCode::from(2);
    };
    let (_, p) = match project(path) {
        Ok(x) => x,
        Err(c) => return c,
    };
    match siqod::tools::ctx(&p, symbol) {
        Ok(text) => {
            print!("{text}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

fn api_cmd(args: &[String]) -> ExitCode {
    let [target] = args else {
        eprintln!("usage: siq api <file.sq | std.module>");
        return ExitCode::from(2);
    };
    if let Some(m) = target.strip_prefix("std.") {
        if siqod::stdlib::source(m).is_none() {
            let names: Vec<&str> = siqod::stdlib::MODULES.iter().map(|(n, _)| *n).collect();
            eprintln!("error: no module `std.{m}`; modules: {}", names.join(", "));
            return ExitCode::FAILURE;
        }
        let file = SourceFile::new("api.sq", format!("use std.{m}\n"));
        let p = siqod::tools::Project::load(&file).unwrap_or_else(|_| unreachable!("library modules parse"));
        print!("{}", siqod::tools::api(&p, Some(m)));
        return ExitCode::SUCCESS;
    }
    match project(target) {
        Ok((_, p)) => {
            print!("{}", siqod::tools::api(&p, None));
            ExitCode::SUCCESS
        }
        Err(c) => c,
    }
}

fn query_cmd(args: &[String]) -> ExitCode {
    match args {
        [kind, at] if kind == "type" => {
            let mut parts = at.rsplitn(3, ':');
            let (Some(col), Some(line), Some(path)) = (parts.next(), parts.next(), parts.next()) else {
                eprintln!("usage: siq query type <file.sq:line:col>");
                return ExitCode::from(2);
            };
            let (Ok(line), Ok(col)) = (line.parse(), col.parse()) else {
                eprintln!("error: line and column must be numbers");
                return ExitCode::from(2);
            };
            let (file, p) = match project(path) {
                Ok(x) => x,
                Err(c) => return c,
            };
            let found = siqod::tools::offset(&file, line, col).and_then(|pos| siqod::tools::type_at(&p, pos));
            match found {
                Some((ty, span)) => {
                    println!("{ty}\n  `{}`", file.slice(span).lines().next().unwrap_or(""));
                    ExitCode::SUCCESS
                }
                None => {
                    eprintln!("error: no expression at {line}:{col}");
                    ExitCode::FAILURE
                }
            }
        }
        [kind, path, name] if kind == "callers" => {
            let (file, p) = match project(path) {
                Ok(x) => x,
                Err(c) => return c,
            };
            let uses = siqod::tools::callers(&p, name);
            for s in &uses {
                let (line, col) = file.line_col(s.lo);
                println!("{}:{line}:{col}: {}", file.name, file.line_text(line).trim());
            }
            if uses.is_empty() {
                eprintln!("no uses of `{name}`");
            }
            ExitCode::SUCCESS
        }
        _ => {
            eprintln!("usage: siq query type <file.sq:line:col> | siq query callers <file.sq> <fn>");
            ExitCode::from(2)
        }
    }
}

fn lsp_cmd() -> ExitCode {
    let code = driver::with_big_stack(|| siqod::lsp::serve(std::io::stdin().lock(), std::io::stdout().lock()));
    ExitCode::from(code as u8)
}

fn sir_cmd(args: &[String]) -> ExitCode {
    let Some(path) = args.first() else {
        eprintln!("error: no input file");
        return ExitCode::from(2);
    };
    let file = match load(&path) {
        Ok(f) => f,
        Err(c) => return c,
    };
    let opts = match options(args) {
        Ok(o) => o,
        Err(c) => return c,
    };
    let mut diags = vec![];
    // `--async`: which functions suspend and which closure shapes are frames (`coro.rs`).
    if args.iter().any(|a| a == "--async") {
        let built = driver::build_counted(&file, &mut diags, opts);
        report(&mut diags, &file);
        let Some((prog, cx)) = built else { return ExitCode::FAILURE };
        print!("{}", siqod::coro::dump(&prog, &cx));
        return ExitCode::SUCCESS;
    }
    // `--lowered`: the program before `comptime` evaluation and reference counting.
    // `--lowered --rc` adds reference counting, still without `comptime` evaluation.
    let built = if args.iter().any(|a| a == "--lowered") {
        driver::lowered(&file, &mut diags, Options::default()).map(|(mut p, cx)| {
            if args.iter().any(|a| a == "--rc") {
                siqod::rc::insert(&mut p, &cx);
            }
            (p, cx)
        })
    } else {
        driver::build(&file, &mut diags, opts)
    };
    report(&mut diags, &file);
    let Some((prog, cx)) = built else { return ExitCode::FAILURE };
    print!("{}", prog.print(&cx));
    let errs = prog.verify();
    if !errs.is_empty() {
        eprintln!("SIR verification failed:\n{}", errs.join("\n"));
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

fn code_cmd(args: &[String]) -> ExitCode {
    let Some(path) = args.first() else {
        eprintln!("error: no input file");
        return ExitCode::from(2);
    };
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("error: cannot read `{path}`: {e}");
            return ExitCode::from(2);
        }
    };
    let opts = match options(args) {
        Ok(o) => o,
        Err(c) => return c,
    };
    let dump = if args.iter().any(|a| a == "--rt") { siqod::driver::code_text_rt_opt(&text, opts.opt) } else { siqod::driver::code_text_opt(&text, opts.opt) };
    match dump {
        Some(out) => {
            print!("{out}");
            ExitCode::SUCCESS
        }
        None => {
            eprintln!("error: the file does not check");
            ExitCode::FAILURE
        }
    }
}

/// The tokens of a file in a plain line format, which the Siqod lexer in `selfhost/` must
/// reproduce exactly: `T kind lo hi payload`, then `C lo hi` per comment, then `D code lo hi`.
fn lex_cmd(args: &[String]) -> ExitCode {
    let Some(path) = args.first() else {
        eprintln!("error: no input file");
        return ExitCode::from(2);
    };
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("error: cannot read `{path}`: {e}");
            return ExitCode::from(2);
        }
    };
    print!("{}", siqod::lexer::dump(&text));
    ExitCode::SUCCESS
}

/// The result of name resolution on a single file, in a plain line format that the Siqod
/// resolver in `selfhost/` must reproduce: `U lo what` for each identifier use in the file,
/// `L id name lo mutable used` for each local, `D code lo hi` for each finding.
fn resolve_cmd(args: &[String]) -> ExitCode {
    let Some(path) = args.first() else {
        eprintln!("error: no input file");
        return ExitCode::from(2);
    };
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("error: cannot read `{path}`: {e}");
            return ExitCode::from(2);
        }
    };
    match siqod::resolve::dump(&text) {
        Some(out) => {
            print!("{out}");
            ExitCode::SUCCESS
        }
        None => {
            eprintln!("error: syntax errors");
            ExitCode::FAILURE
        }
    }
}

/// What a single file declares, as the type collector sees it (see `tyctx::dump`).
fn types_cmd(args: &[String]) -> ExitCode {
    let Some(path) = args.first() else {
        eprintln!("error: no input file");
        return ExitCode::from(2);
    };
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("error: cannot read `{path}`: {e}");
            return ExitCode::from(2);
        }
    };
    match siqod::tyctx::dump(&text) {
        Some(out) => {
            print!("{out}");
            ExitCode::SUCCESS
        }
        None => {
            eprintln!("error: syntax errors");
            ExitCode::FAILURE
        }
    }
}

/// The type of every expression of a single file (see `typeck::dump`).
fn typeck_cmd(args: &[String]) -> ExitCode {
    let Some(path) = args.first() else {
        eprintln!("error: no input file");
        return ExitCode::from(2);
    };
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("error: cannot read `{path}`: {e}");
            return ExitCode::from(2);
        }
    };
    match siqod::typeck::dump(&text) {
        Some(out) => {
            print!("{out}");
            ExitCode::SUCCESS
        }
        None => {
            eprintln!("error: syntax errors");
            ExitCode::FAILURE
        }
    }
}

/// The findings of effect checking for a single file (see `effects::dump`).
fn effects_cmd(args: &[String]) -> ExitCode {
    let Some(path) = args.first() else {
        eprintln!("error: no input file");
        return ExitCode::from(2);
    };
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("error: cannot read `{path}`: {e}");
            return ExitCode::from(2);
        }
    };
    match siqod::effects::dump(&text) {
        Some(out) => {
            print!("{out}");
            ExitCode::SUCCESS
        }
        None => {
            eprintln!("error: syntax errors");
            ExitCode::FAILURE
        }
    }
}

/// The findings of ownership checking for a single file (see `ownership::dump`).
fn ownership_cmd(args: &[String]) -> ExitCode {
    let Some(path) = args.first() else {
        eprintln!("error: no input file");
        return ExitCode::from(2);
    };
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("error: cannot read `{path}`: {e}");
            return ExitCode::from(2);
        }
    };
    match siqod::ownership::dump(&text) {
        Some(out) => {
            print!("{out}");
            ExitCode::SUCCESS
        }
        None => {
            eprintln!("error: syntax errors");
            ExitCode::FAILURE
        }
    }
}

fn parse_cmd(args: &[String]) -> ExitCode {
    let Some(path) = args.first() else {
        eprintln!("error: no input file");
        return ExitCode::from(2);
    };
    let file = match load(&path) {
        Ok(f) => f,
        Err(c) => return c,
    };
    let mut diags = vec![];
    let module = parser::parse(&file, &mut diags);
    println!("{module:#?}");
    report(&mut diags, &file);
    if diag::has_errors(&diags) { ExitCode::FAILURE } else { ExitCode::SUCCESS }
}

fn explain(args: &[String]) -> ExitCode {
    let Some(code) = args.first() else {
        for (c, e) in diag::CODES {
            println!("{c}  {e}");
        }
        return ExitCode::SUCCESS;
    };
    match diag::explain(code) {
        Some(e) => {
            println!("{}: {e}", code.to_uppercase());
            ExitCode::SUCCESS
        }
        None => {
            eprintln!("error: unknown diagnostic code `{code}`");
            ExitCode::from(2)
        }
    }
}

fn write_executable(path: &str, bytes: &[u8]) -> std::io::Result<()> {
    // A new file: macOS keeps the code signature of a file it has run and kills
    // the process when the file is rewritten in place.
    let _ = std::fs::remove_file(path);
    std::fs::write(path, bytes)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))?;
    }
    Ok(())
}
