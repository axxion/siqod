//! The generation benchmark (`bench/gen`): every task has cases, and the
//! reference Siqod solution passes all of them on the interpreter.

use siqod::driver;
use siqod::interp::Interp;
use siqod::lower::Options;
use siqod::source::SourceFile;

fn run(src: String, args: Vec<String>) -> Result<String, String> {
    driver::with_big_stack(move || {
        let file = SourceFile::new("t.sq", src);
        let mut diags = vec![];
        let Some((prog, cx)) = driver::build(&file, &mut diags, Options::default()) else {
            return Err(siqod::diag::render_human(&diags, &file));
        };
        let mut it = Interp::new(&prog, &cx);
        it.args = args;
        let r = it.call(prog.main.unwrap(), vec![]);
        let out = it.out.borrow().clone();
        r.map(|_| out).map_err(|t| t.msg)
    })
}

#[test]
fn reference_solutions_pass_every_case() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../bench/gen");
    let mut tasks: Vec<_> = std::fs::read_dir(format!("{root}/tasks")).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    tasks.sort();
    assert!(tasks.len() >= 20);
    for task in tasks {
        let cases = std::fs::read_to_string(format!("{root}/tasks/{task}/cases.txt")).unwrap();
        assert!(std::fs::metadata(format!("{root}/tasks/{task}/task.md")).is_ok(), "{task}: no task.md");
        let src = std::fs::read_to_string(format!("{root}/reference/siqod/{task}.sq")).unwrap_or_else(|_| panic!("{task}: no reference solution"));
        assert!(!cases.trim().is_empty(), "{task}: no cases");
        for line in cases.lines() {
            let (args, want) = line.split_once("=>").unwrap();
            let args: Vec<String> = args.split_whitespace().map(str::to_string).collect();
            let want = want.strip_prefix(' ').unwrap_or(want);
            let got = run(src.clone(), args.clone()).unwrap_or_else(|e| panic!("{task} {args:?}: {e}"));
            assert_eq!(got.trim_end(), want.trim_end(), "{task} {args:?}");
        }
    }
}
