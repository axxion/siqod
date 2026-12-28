//! Every program under `bench/` still passes `siq check`, so that a change of the language or the library does not
//! leave a benchmark that nobody can run. A directory with a `siq.toml` is checked as one package, any other `.sq`
//! file by itself.

mod common;

use std::path::{Path, PathBuf};

/// Not checked here: `bench/ui/spike` holds libraries and programs that are put together into packages before they
/// are checked, which `ui_spike.rs` does for every one of them.
const ASSEMBLED_ELSEWHERE: &str = "ui/spike";

/// Meant not to compile.
const REFUSED: &[&str] = &["gen/eval61/reference/failing/siqod/compile.sq"];

/// The package directories and the files outside a package under `dir`.
fn collect(dir: &Path, packages: &mut Vec<PathBuf>, files: &mut Vec<PathBuf>) {
    if dir.join("siq.toml").is_file() {
        packages.push(dir.to_path_buf());
        return;
    }
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        // `target` and hidden directories hold what a run of a benchmark left behind.
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if path.is_dir() {
            if name != "target" && !name.starts_with('.') && !path.ends_with(ASSEMBLED_ELSEWHERE) {
                collect(&path, packages, files);
            }
        } else if name.ends_with(".sq") {
            files.push(path);
        }
    }
}

#[test]
fn every_benchmark_source_checks() {
    let bench = common::root().join("bench");
    let (mut packages, mut files) = (Vec::new(), Vec::new());
    collect(&bench, &mut packages, &mut files);
    for refused in REFUSED {
        assert!(files.iter().any(|f| f.ends_with(refused)), "{refused} is listed as refused and is not there");
    }
    let units: Vec<(PathBuf, Option<String>)> = packages
        .into_iter()
        .map(|p| (p, None))
        .chain(files.into_iter().map(|f| (f.parent().unwrap().to_path_buf(), Some(f.file_name().unwrap().to_string_lossy().into_owned()))))
        .collect();
    assert!(units.len() > 300, "only {} programs found under bench/", units.len());
    let failures: Vec<String> = common::parallel(&units, |(dir, file)| {
        let mut args = vec!["check", "--brief"];
        args.extend(file.as_deref());
        let o = common::siq_in(dir, &args);
        let path = file.as_ref().map_or_else(|| dir.clone(), |f| dir.join(f));
        let refused = REFUSED.iter().any(|r| path.ends_with(r));
        match (o.status == 0, refused) {
            (true, false) | (false, true) => None,
            (true, true) => Some(format!("{}: is meant not to compile and checks", path.display())),
            (false, false) => Some(format!("{}:\n{}{}", path.display(), o.stdout, o.stderr)),
        }
    })
    .into_iter()
    .flatten()
    .collect();
    assert!(failures.is_empty(), "{} benchmark programs do not check:\n{}", failures.len(), failures.join("\n"));
}
