//! The compilation pipeline shared by the `siq` commands.

use crate::diag::{self, Diag};
use crate::lower::{self, Options};
use crate::sir::Program;
use crate::source::SourceFile;
use crate::tyctx::TyCtx;

/// Run every check. Diagnostics are appended to `diags`; returns the checked
/// state needed for code generation when there are no errors.
pub fn check(file: &SourceFile, diags: &mut Vec<Diag>) -> Option<Checked> {
    let mut module = crate::parser::parse(file, diags);
    // The other files of a package program: each module's items get their qualified names.
    for part in file.parts().iter().skip(1) {
        let mut m = crate::parser::parse_range(file, part.lo as usize, part.hi as usize, diags);
        if let Some(id) = &part.module {
            crate::qualify::qualify(&mut m.items, id, diags);
        }
        module.items.extend(m.items);
    }
    if diag::has_syntax_errors(diags) {
        return None;
    }
    if file.package.is_some() {
        crate::qualify::wire_imports(&mut module, file, diags);
        crate::caps::check(&module, file, diags);
    }
    let user_len = file.text.len() as u32;
    let before = diags.len();
    let combined = crate::stdlib::link(file, &mut module, diags);
    if diags.len() > before {
        return None;
    }
    let mut all = vec![];
    let res = crate::resolve::resolve(&module, &mut all);
    let mut cx = crate::tyctx::collect(&module, &mut all);
    let tr = crate::typeck::check(&module, &res, &mut cx, &mut all);
    crate::effects::check(&module, &res, &cx, &tr, &mut all);
    crate::ownership::check(&module, &res, &cx, &tr, &mut all);
    // The library is checked like user code; its errors are compiler bugs, reported as such.
    let (user, lib): (Vec<Diag>, Vec<Diag>) = all.into_iter().partition(|d| d.span.lo < user_len || d.code == "E0217");
    diags.extend(user);
    for d in lib.iter().filter(|d| d.severity == diag::Severity::Error) {
        if let Some((name, lo, hi)) = crate::stdlib::module_at(&combined.text, user_len as usize, d.span.lo as usize) {
            diags.push(crate::stdlib::lib_error(name, &combined.text[lo..hi], d, lo));
        }
    }
    Some(Checked { module, res, cx, tr, combined })
}

pub struct Checked {
    pub module: crate::ast::Module,
    pub res: crate::resolve::Resolution,
    pub cx: TyCtx,
    pub tr: crate::typeck::TypeckResult,
    /// The user text followed by the linked library text; spans index it.
    pub combined: SourceFile,
}

/// Check and lower to SIR. `None` if the file has errors.
pub fn build(file: &SourceFile, diags: &mut Vec<Diag>, opts: Options) -> Option<(Program, TyCtx)> {
    let (mut prog, mut cx) = build_counted(file, diags, opts)?;
    crate::coro::transform(&mut prog, &mut cx);
    Some((prog, cx))
}

/// `build` before functions that wait become state machines (`siq sir --async` analyzes this).
pub fn build_counted(file: &SourceFile, diags: &mut Vec<Diag>, opts: Options) -> Option<(Program, TyCtx)> {
    let mut c = check(file, diags)?;
    if diag::has_errors(diags) {
        return None;
    }
    let mut prog = lower::lower(&c.module, &c.res, &mut c.cx, &c.tr, opts);
    crate::comptime::evaluate(&mut prog, &c.cx, opts.comptime_fuel, diags);
    if diag::has_errors(diags) {
        return None;
    }
    crate::opt::run(&mut prog, &c.cx, opts.opt);
    crate::rc::insert(&mut prog, &c.cx);
    prog.files = src_files(file);
    Some((prog, c.cx))
}

/// The files of `file` with their line starts, for the traces of native traps.
pub fn src_files(file: &SourceFile) -> Vec<crate::sir::SrcFile> {
    file.parts()
        .iter()
        .map(|p| {
            let mut lines = vec![p.lo];
            for (i, b) in file.text.as_bytes()[p.lo as usize..p.hi as usize].iter().enumerate() {
                if *b == b'\n' {
                    lines.push(p.lo + i as u32 + 1);
                }
            }
            crate::sir::SrcFile { name: p.name.clone(), lo: p.lo, hi: p.hi, lines }
        })
        .collect()
}

/// The program as lowering leaves it: before `comptime` evaluation and reference counting.
pub fn lowered(file: &SourceFile, diags: &mut Vec<Diag>, opts: Options) -> Option<(Program, TyCtx)> {
    let mut c = check(file, diags)?;
    if diag::has_errors(diags) {
        return None;
    }
    let prog = lower::lower(&c.module, &c.res, &mut c.cx, &c.tr, opts);
    Some((prog, c.cx))
}

/// The lowered program of a single file as text (`siq sir --lowered`), `None` when the file does not check.
/// With `rc`, reference counting is inserted as well (still without `comptime` evaluation).
pub fn lowered_text(text: &str, rc: bool) -> Option<String> {
    let file = SourceFile::new("t.sq", text);
    let mut diags = vec![];
    let (mut prog, cx) = lowered(&file, &mut diags, Options::default())?;
    if rc {
        crate::rc::insert(&mut prog, &cx);
    }
    Some(prog.print(&cx))
}

/// `siq sir --async` of a single file: which functions suspend and which closure shapes are frames
/// (`coro.rs`); `None` when the file does not check.
pub fn async_text(text: &str) -> Option<String> {
    let file = SourceFile::new("t.sq", text);
    let mut diags = vec![];
    let (prog, cx) = build_counted(&file, &mut diags, Options::default())?;
    Some(crate::coro::dump(&prog, &cx))
}

/// The program as `siq build` hands it to the code generator (`comptime` evaluated, reference counts
/// inserted) as text (`siq sir`). `None` when the file does not check; `Some(Err(heads))` with the
/// `error[CODE]: message` line of each error when `comptime` evaluation fails.
pub fn built_text(text: &str) -> Option<Result<String, Vec<String>>> {
    built_text_opt(text, 0)
}

/// `built_text` with the optimizer passes `passes` (`crate::opt`) run after `comptime` evaluation.
pub fn built_text_opt(text: &str, passes: u32) -> Option<Result<String, Vec<String>>> {
    let file = SourceFile::new("t.sq", text);
    let mut diags = vec![];
    let (mut prog, mut cx) = lowered(&file, &mut diags, Options::default())?;
    crate::comptime::evaluate(&mut prog, &cx, Options::default().comptime_fuel, &mut diags);
    if diag::has_errors(&diags) {
        return Some(Err(diags.iter().filter(|d| d.severity == diag::Severity::Error).map(|d| format!("error[{}]: {}", d.code, d.msg)).collect()));
    }
    crate::opt::run(&mut prog, &cx, passes);
    crate::rc::insert(&mut prog, &cx);
    crate::coro::transform(&mut prog, &mut cx);
    Some(Ok(prog.print(&cx)))
}

/// The machine code of a single file without the runtime (`siq code`), `None` when the file does not
/// check: `F name` and the hex of the function's bytes per function, then `T offset message` per trap
/// site. Functions the native backend cannot compile are listed as `U message` instead.
pub fn code_text(text: &str) -> Option<String> {
    // Without the runtime there is no data area for the caches of `memo`.
    code_text_opt(text, crate::opt::ALL & !crate::opt::MEMO)
}

/// `code_text` with the optimizer passes `passes`.
pub fn code_text_opt(text: &str, passes: u32) -> Option<String> {
    let file = SourceFile::new("t.sq", text);
    let mut diags = vec![];
    let (prog, mut cx) = build(&file, &mut diags, Options { opt: passes, ..Options::default() })?;
    let mut out = String::new();
    match crate::codegen::compile(&prog, &mut cx, crate::codegen::Target::Jit, Default::default()) {
        Err(errs) => {
            for e in errs {
                out.push_str(&format!("U {e}\n"));
            }
        }
        Ok(n) => {
            let starts: Vec<usize> = (0..prog.funcs.len()).map(|i| n.asm.label_pos(n.funcs[&crate::sir::FuncId(i as u32)]).unwrap()).collect();
            for (i, f) in prog.funcs.iter().enumerate() {
                let end = starts.get(i + 1).copied().unwrap_or(n.asm.code.len());
                out.push_str(&format!("F {}\n", f.name));
                for b in &n.asm.code[starts[i]..end] {
                    out.push_str(&format!("{b:02x}"));
                }
                out.push('\n');
            }
            for (at, msg) in &n.traps {
                out.push_str(&format!("T {at} {msg}\n"));
            }
        }
    }
    Some(out)
}

/// The program compiled with the runtime for Linux (`siq code FILE --rt`): `F name` and the hex of each
/// compiled function (those `main` reaches), `H` and the hex of everything after them (drop functions,
/// closure thunks, static variants, runtime helpers, the entry point and the static strings), `R` per
/// relocation, `T` per trap site, `D` the data size and `E` the entry offset; or `U` per rejection.
pub fn code_text_rt(text: &str) -> Option<String> {
    code_text_rt_opt(text, crate::opt::ALL)
}

/// `code_text_rt` with the optimizer passes `passes`.
pub fn code_text_rt_opt(text: &str, passes: u32) -> Option<String> {
    let file = SourceFile::new("t.sq", text);
    let mut diags = vec![];
    let (prog, mut cx) = build(&file, &mut diags, Options { opt: passes, ..Options::default() })?;
    let mut out = String::new();
    let opts = crate::runtime::RuntimeOptions::default();
    match crate::codegen::compile(&prog, &mut cx, crate::codegen::Target::Linux, opts) {
        Err(errs) => {
            for e in errs {
                out.push_str(&format!("U {e}
"));
            }
        }
        Ok(n) => {
            let hex = |bs: &[u8]| bs.iter().map(|b| format!("{b:02x}")).collect::<String>();
            let mut starts: Vec<(usize, usize)> = (0..prog.funcs.len()).filter_map(|i| n.asm.label_pos(n.funcs[&crate::sir::FuncId(i as u32)]).map(|p| (p, i))).collect();
            starts.sort();
            for (k, (p, i)) in starts.iter().enumerate() {
                let end = starts.get(k + 1).map(|s| s.0).unwrap_or(n.funcs_end);
                out.push_str(&format!("F {}
{}
", prog.funcs[*i].name, hex(&n.asm.code[*p..end])));
            }
            out.push_str(&format!("H
{}
", hex(&n.asm.code[n.funcs_end..])));
            for r in &n.asm.relocs {
                out.push_str(&format!("R {} {} {} {:?}
", r.offset, r.sym, r.addend, r.kind));
            }
            for (at, msg) in &n.traps {
                out.push_str(&format!("T {at} {msg}
"));
            }
            out.push_str(&format!("D {}
E {}
", n.data_size, n.asm.label_pos(n.entry.unwrap()).unwrap()));
        }
    }
    Some(out)
}

/// Run `f` on a thread with a large stack (deeply recursive programs).
pub fn with_big_stack<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
    std::thread::Builder::new().stack_size(512 << 20).spawn(f).expect("spawn interpreter thread").join().expect("interpreter thread panicked")
}
