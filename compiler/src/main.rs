//! `siq` — the Siqod toolchain.

use siqod::diag::{self, Diag};
use siqod::parser;
use siqod::source::SourceFile;
use std::process::ExitCode;

const HELP: &str = "siq — Siqod toolchain

USAGE:
    siq check [--json] <file.sq>...   Parse and check files; report diagnostics
    siq parse <file.sq>               Print the syntax tree
    siq sir <file.sq>                 Print the intermediate representation
    siq explain <CODE>                Explain a diagnostic code (e.g. E0104)
    siq version                       Print version
";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(cmd) = args.first() else {
        print!("{HELP}");
        return ExitCode::SUCCESS;
    };
    let rest = &args[1..];
    match cmd.as_str() {
        "check" => check(rest),
        "parse" => parse_cmd(rest),
        "sir" => sir_cmd(rest),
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

fn load(path: &str) -> Result<SourceFile, ExitCode> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(SourceFile::new(path.replace('\\', "/"), text)),
        Err(e) => {
            eprintln!("error: cannot read `{path}`: {e}");
            Err(ExitCode::from(2))
        }
    }
}

fn check(args: &[String]) -> ExitCode {
    let json = args.iter().any(|a| a == "--json");
    let files: Vec<&String> = args.iter().filter(|a| !a.starts_with("--")).collect();
    if files.is_empty() {
        eprintln!("error: no input files");
        return ExitCode::from(2);
    }
    let mut failed = false;
    let mut outputs = vec![];
    for path in files {
        let file = match load(path) {
            Ok(f) => f,
            Err(c) => return c,
        };
        let mut diags: Vec<Diag> = vec![];
        let module = parser::parse(&file, &mut diags);
        if !siqod::diag::has_syntax_errors(&diags) {
            let res = siqod::resolve::resolve(&module, &mut diags);
            let mut cx = siqod::tyctx::collect(&module, &mut diags);
            let tr = siqod::typeck::check(&module, &res, &mut cx, &mut diags);
            siqod::effects::check(&module, &res, &cx, &tr, &mut diags);
            siqod::ownership::check(&module, &res, &cx, &tr, &mut diags);
        }
        diags.sort_by_key(|d| d.span.lo);
        failed |= diag::has_errors(&diags);
        if json {
            outputs.push(diag::render_json(&diags, &file));
        } else if !diags.is_empty() {
            eprint!("{}", diag::render_human(&diags, &file));
        }
    }
    if json {
        println!("[{}]", outputs.join(","));
    } else if !failed {
        eprintln!("ok");
    }
    if failed { ExitCode::FAILURE } else { ExitCode::SUCCESS }
}

fn parse_cmd(args: &[String]) -> ExitCode {
    let Some(path) = args.first() else {
        eprintln!("error: no input file");
        return ExitCode::from(2);
    };
    let file = match load(path) {
        Ok(f) => f,
        Err(c) => return c,
    };
    let mut diags = vec![];
    let module = parser::parse(&file, &mut diags);
    println!("{module:#?}");
    if !diags.is_empty() {
        eprint!("{}", diag::render_human(&diags, &file));
    }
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

fn sir_cmd(args: &[String]) -> ExitCode {
    let Some(path) = args.first() else {
        eprintln!("error: no input file");
        return ExitCode::from(2);
    };
    let file = match load(path) {
        Ok(f) => f,
        Err(c) => return c,
    };
    let mut diags = vec![];
    let module = parser::parse(&file, &mut diags);
    if diag::has_syntax_errors(&diags) {
        eprint!("{}", diag::render_human(&diags, &file));
        return ExitCode::FAILURE;
    }
    let res = siqod::resolve::resolve(&module, &mut diags);
    let mut cx = siqod::tyctx::collect(&module, &mut diags);
    let tr = siqod::typeck::check(&module, &res, &mut cx, &mut diags);
    if diag::has_errors(&diags) {
        eprint!("{}", diag::render_human(&diags, &file));
        return ExitCode::FAILURE;
    }
    let prog = siqod::lower::lower(&module, &res, &mut cx, &tr, siqod::lower::Options::default());
    print!("{}", prog.print(&cx));
    let errs = prog.verify();
    if !errs.is_empty() {
        eprintln!("SIR verification failed:
{}", errs.join("
"));
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}
