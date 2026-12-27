//! Every command takes its own options and refuses every other one before it does anything, and so does an option that has lost its
//! value (`selfhost/src/cliopts.sq` holds the one table). The commands are read from `siq help`, so that a command added there is
//! held to the rule too, and what `help` names is taken.

mod common;

/// The status of a refused command line: `siq build` ends with 1, as for any build that fails.
fn refused(command: &str) -> i32 {
    if command == "build" { 1 } else { 2 }
}

/// Commands and spellings that `help` does not list.
const UNLISTED: &[&[&str]] = &[
    &["--version"],
    &["-V"],
    &["help"],
    &["--help"],
    &["-h"],
    &["shader"],
    &["lex"],
    &["resolve"],
    &["types"],
    &["typeck"],
    &["effects"],
    &["ownership"],
    &["fmtdump"],
    &["pkg"],
    &["ui"],
    &["art"],
];

fn help() -> String {
    let dir = common::scratch("options-help");
    common::siq_in(&dir, &["help"]).stdout
}

/// The commands a line of the usage names (`siq pkg pack|publish`: one each), with the text that belongs to them.
fn sections(help: &str) -> Vec<(Vec<String>, String)> {
    let mut out: Vec<(Vec<String>, String)> = vec![];
    let mut open: Vec<usize> = vec![];
    for line in help.lines() {
        if let Some(rest) = line.strip_prefix("    siq ") {
            let words: Vec<&str> = rest.split_whitespace().take_while(|w| w.chars().all(|c| c.is_ascii_lowercase() || c == '|')).collect();
            assert!(!words.is_empty(), "a line of the usage that names no command: {line}");
            open.clear();
            let mut commands = vec![Vec::<String>::new()];
            for w in words {
                commands = w.split('|').flat_map(|alt| commands.iter().map(move |c| [c.clone(), vec![alt.to_string()]].concat())).collect();
            }
            for c in commands {
                open.push(out.len());
                out.push((c, line.to_string()));
            }
        } else if line.starts_with("    (") {
            open.clear();
        } else {
            for &k in &open {
                out[k].1.push('\n');
                out[k].1.push_str(line);
            }
        }
    }
    out
}

/// The options written in `text`, each with a value to give it where it is written `--x=`. A command line quoted in backquotes
/// (`lock --release`) is another command's and is left out.
fn options_in(text: &str) -> Vec<String> {
    let text: String = text.split('`').enumerate().filter(|(k, part)| k % 2 == 0 || !part.contains(' ')).map(|(_, part)| part).collect::<Vec<_>>().join(" ");
    let mut out = vec![];
    for (at, _) in text.match_indices("--") {
        let rest = &text[at + 2..];
        let len = rest.find(|c: char| !(c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')).unwrap_or(rest.len());
        if len == 0 {
            continue;
        }
        let name = &text[at..at + 2 + len];
        let option = match name {
            "--opt" if rest[len..].starts_with('=') => "--opt=none".to_string(),
            "--disable-pass" => "--disable-pass=gvn".to_string(),
            "--opt-bisect-limit" => "--opt-bisect-limit=0".to_string(),
            _ => name.to_string(),
        };
        out.push(option);
    }
    out.sort();
    out.dedup();
    out
}

fn all_commands() -> Vec<Vec<String>> {
    let help = help();
    let mut out: Vec<Vec<String>> = sections(&help).into_iter().map(|s| s.0).collect();
    assert!(out.len() > 40, "the usage lists too few commands: {out:?}");
    out.extend(UNLISTED.iter().map(|c| c.iter().map(|w| w.to_string()).collect()));
    out.sort();
    out.dedup();
    out
}

#[test]
fn every_command_refuses_an_option_it_does_not_take() {
    let dir = common::scratch("options-unknown");
    let mut bad = vec![];
    for command in all_commands() {
        for option in ["--no-such-option", "--accept-everything=1", "-Z"] {
            let mut args: Vec<&str> = command.iter().map(|w| w.as_str()).collect();
            args.push(option);
            let o = common::siq_in(&dir, &args);
            if o.status != refused(args[0]) || !o.stderr.contains(&format!("unknown option `{option}`")) {
                bad.push(format!("{args:?}: status {}: {}{}", o.status, o.stdout.lines().next().unwrap_or(""), o.stderr.lines().next().unwrap_or("")));
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
    let left: Vec<_> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name()).collect();
    assert!(left.is_empty(), "a refused command wrote {left:?}");
}

#[test]
fn every_option_the_usage_names_is_taken() {
    let help = help();
    let dir = common::scratch("options-named");
    // Each option with the commands of the text that names it: a line of several (`pkg pack|publish`) is held to one of them taking it.
    let mut cases: Vec<(Vec<Vec<String>>, String)> = vec![];
    let all = sections(&help);
    for (command, text) in &all {
        let line = text.lines().next().unwrap_or("");
        let shared: Vec<Vec<String>> = all.iter().filter(|s| s.1.lines().next() == Some(line)).map(|s| s.0.clone()).collect();
        for option in options_in(text) {
            let case = (if line.contains('|') && !line.contains("[--") { shared.clone() } else { vec![command.clone()] }, option);
            if !cases.contains(&case) {
                cases.push(case);
            }
        }
    }
    // `    (build, run) [--x]`: an option of each of the commands in the brackets.
    for line in help.lines().filter_map(|l| l.strip_prefix("    (")) {
        let (commands, options) = line.split_once(')').unwrap();
        for command in commands.split(',') {
            for option in options_in(options) {
                cases.push((vec![vec![command.trim().to_string()]], option));
            }
        }
    }
    assert!(cases.len() > 100, "the usage names too few options: {cases:?}");
    let mut bad = vec![];
    for (commands, option) in cases {
        let mut refusals = vec![];
        let taken = commands.iter().any(|command| {
            // (`x` is no file and no number: the command stops at it, if it has not stopped before)
            let mut args: Vec<&str> = command.iter().map(|w| w.as_str()).collect();
            args.push(&option);
            // (a watch waits for changes for ever: a count that is none stops the command after the option was taken)
            if option == "--watch" {
                args.push("--max-runs");
            }
            args.push("x");
            let o = common::siq_in(&dir, &args);
            if o.stderr.contains("unknown option") {
                refusals.push(format!("{args:?}: {}", o.stderr.lines().next().unwrap_or("")));
                return false;
            }
            true
        });
        if !taken {
            bad.append(&mut refusals);
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
fn an_option_that_has_lost_its_value_is_refused() {
    let dir = common::scratch("options-value");
    std::fs::write(dir.join("p.sq"), "fn main(){\n  print(\"ran\")\n}\ntest \"t\"{\n  print(\"ran\")\n}\n").unwrap();
    let commands: &[&[&str]] = &[
        &["run", "p.sq"],
        &["run", "p.sq", "--watch"],
        &["test", "p.sq"],
        &["check", "p.sq"],
        &["build", "p.sq"],
        &["bench", "p.sq"],
        &["profile"],
        &["fuzz", "p.sq"],
        &["fix", "p.sq"],
        &["sir", "p.sq"],
        &["code", "p.sq"],
        &["ctx", "p.sq", "main"],
        &["api", "p.sq"],
        &["query", "refs", "main"],
        &["rename", "a", "b"],
        &["migrate"],
        &["lock"],
        &["semver"],
        &["lsp"],
        &["ui", "bench"],
        &["art", "shot"],
        &["art", "bench"],
        &["font", "bake"],
        &["bind", "h.h"],
        &["shader"],
    ];
    for command in commands {
        for tail in [&["--std"][..], &["--std", ""], &["--std", "--"]] {
            let args = [*command, tail].concat();
            let o = common::siq_in(&dir, &args);
            assert_eq!(o.status, refused(args[0]), "{args:?}: {}{}", o.stdout, o.stderr);
            assert!(o.stderr.contains("`--std` needs a value"), "{args:?}: {}", o.stderr);
            assert!(o.stdout.is_empty(), "{args:?}: {}", o.stdout);
        }
    }
}

#[test]
fn the_words_after_the_program_of_run_are_the_programs() {
    let dir = common::scratch("options-program");
    std::fs::write(dir.join("p.sq"), "fn main(){\n  for a in args(){\n    print(a)\n  }\n}\n").unwrap();
    let o = common::siq_in(&dir, &["run", "p.sq", "--no-such-option", "-x", "word"]);
    assert_eq!((o.status, o.stdout.as_str()), (0, "--no-such-option\n-x\nword\n"), "{}", o.stderr);
    let o = common::siq_in(&dir, &["run", "p.sq", "--", "--std", "--accept-caps", "--json"]);
    assert_eq!((o.status, o.stdout.as_str()), (0, "--std\n--accept-caps\n--json\n"), "{}", o.stderr);
    // What `siq run` would take out of the words and then ignore is refused.
    for args in [&["run", "p.sq", "--accept-caps"][..], &["run", "p.sq", "--accept-cap", "a:fs"], &["run", "p.sq", "--json"], &["run", "--no-such-option", "p.sq"]] {
        let o = common::siq_in(&dir, args);
        assert_eq!(o.status, 2, "{args:?}: {}{}", o.stdout, o.stderr);
        assert!(o.stderr.contains("unknown option"), "{args:?}: {}", o.stderr);
        assert!(o.stdout.is_empty(), "{args:?}: {}", o.stdout);
    }
    for command in ["build", "check", "test"] {
        let o = common::siq_in(&dir, &[command, "p.sq", "--accept-caps"]);
        assert_eq!(o.status, refused(command), "{command}: {}{}", o.stdout, o.stderr);
        assert!(o.stderr.contains("unknown option `--accept-caps`"), "{command}: {}", o.stderr);
    }
}
