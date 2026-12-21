//! The second synthetic batch (`tools/synth/tasks_b.jsonl`, `corpus/synth-b`, item 9.888): 195 tasks in the three weakest areas (errors,
//! regex, collections), 15 of them held out, 180 solutions that passed `fmt --check`, `check` and `test` (and `test --sim`) and 68 repair
//! pairs. The held-out tasks are the ones a model is measured on, so none of them may reach the training files (`verified.jsonl`,
//! `repair_pairs.jsonl`) or the solutions. The solutions were written against one compiler, so a sample of them (every 15th) is checked
//! again here with the compiler under test: a change that breaks them is a change a model will meet.

mod common;

use std::collections::BTreeSet;
use std::path::PathBuf;

fn root() -> PathBuf {
    common::root()
}

fn read(rel: &str) -> String {
    std::fs::read_to_string(root().join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}")).replace("\r\n", "\n")
}

/// The ids named by `"key": "synb_NNN"` on each line of a jsonl file.
fn ids(text: &str, key: &str) -> Vec<String> {
    let pat = format!("\"{key}\": \"");
    text.lines().filter(|l| !l.trim().is_empty()).map(|l| {
        let at = l.find(&pat).unwrap_or_else(|| panic!("no {key} in `{}`", &l[..l.len().min(60)])) + pat.len();
        l[at..].split('"').next().unwrap().to_string()
    }).collect()
}

#[test]
fn the_held_out_tasks_are_in_no_training_file() {
    let tasks = ids(&read("tools/synth/tasks_b.jsonl"), "id");
    assert_eq!(tasks.len(), 195);
    let held: BTreeSet<String> = read("tools/synth/heldout_b.txt").lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect();
    assert_eq!(held.len(), 15);
    for h in &held {
        assert!(tasks.contains(h), "{h} is held out but is not a task");
    }
    let verified = ids(&read("corpus/synth-b/verified.jsonl"), "task_id");
    let pairs = ids(&read("corpus/synth-b/repair_pairs.jsonl"), "task_id");
    assert_eq!(verified.len(), 180);
    assert_eq!(pairs.len(), 68);
    for id in verified.iter().chain(pairs.iter()) {
        assert!(!held.contains(id), "{id} is held out and is in a training file");
    }
    let sols: BTreeSet<String> = std::fs::read_dir(root().join("corpus/synth-b/solutions")).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().to_string()).collect();
    assert_eq!(sols.len(), 180);
    for h in &held {
        assert!(!sols.contains(h), "{h} is held out and has a solution");
    }
    for t in tasks.iter().filter(|t| !held.contains(*t)) {
        assert!(sols.contains(t), "{t} has no solution");
        assert!(verified.contains(t), "{t} is not in verified.jsonl");
    }
}

#[test]
fn a_sample_of_the_solutions_still_passes_with_this_compiler() {
    let dir = root().join("corpus/synth-b/solutions");
    let mut names: Vec<String> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().to_string()).collect();
    names.sort();
    let sample: Vec<&String> = names.iter().step_by(15).collect();
    assert!(sample.len() >= 12, "{} in the sample", sample.len());
    let bad: Vec<String> = common::parallel(&sample, |name| {
        let pkg = dir.join(name.as_str());
        for args in [&["fmt", "--check", "src/main.sq"][..], &["check"][..], &["test"][..]] {
            let o = common::siq_in(&pkg, args);
            if o.status != 0 {
                return Some(format!("{name}: `siq {}` exited {}: {}{}", args.join(" "), o.status, o.stdout, o.stderr));
            }
        }
        None
    })
    .into_iter()
    .flatten()
    .collect();
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}
