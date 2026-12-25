//! `siq run --record FILE` and `siq run --replay FILE` (9.364 step 1, 9.550): a run writes the answers of the host to a journal, a replay serves
//! them and checks the name and the argument digest of every call. The journal is `docs/design.md`, "Record and replay"; the codec, the checks of
//! the file and the oracle are also tested inside the compiler (`selfhost/src/recordhost.sq`, `siq test` in `selfhost`).

mod common;

use common::sha256::{hex, sha256};
use common::{out_of, output_within, scratch, Out};
use std::path::{Path, PathBuf};
use std::process::Command;

fn run(dir: &Path, args: &[&str], env: &[(&str, &str)]) -> Out {
    let mut cmd = Command::new(common::siq());
    cmd.current_dir(dir).args(args);
    for (k, v) in env {
        cmd.env(k, v);
    }
    out_of(output_within(&mut cmd).unwrap())
}

fn put(dir: &Path, name: &str, text: &str) {
    std::fs::write(dir.join(name), text).unwrap();
}

/// What the program of `src` answers in the real world, recorded in `j.rec`, then served back in a replay: both outputs and statuses.
fn record_replay(dir: &Path, file: &str, args: &[&str], env: &[(&str, &str)]) -> (Out, Out) {
    let mut a = vec!["run", file, "--record", "j.rec"];
    if !args.is_empty() {
        a.push("--");
        a.extend_from_slice(args);
    }
    let rec = run(dir, &a, env);
    let rep = run(dir, &["run", file, "--replay", "j.rec"], &[]);
    (rec, rep)
}

fn journal(dir: &Path, name: &str) -> String {
    std::fs::read_to_string(dir.join(name)).unwrap()
}

/// A journal with the same head, these body lines, and the end line that fits them (the count and the checksum): what a hostile editor who knows
/// the format can make. The oracle, not the checksum, has to catch it.
fn seal(head: &[&str], body: &[String]) -> String {
    let mut text = String::new();
    for l in head {
        text.push_str(l);
        text.push('\n');
    }
    for l in body {
        text.push_str(l);
        text.push('\n');
    }
    let sum = hex(&sha256(text.as_bytes()));
    text.push_str(&format!("Z {} {}\n", body.len(), sum));
    text
}

fn parts(text: &str) -> (Vec<String>, Vec<String>) {
    let lines: Vec<String> = text.lines().map(|l| l.to_string()).collect();
    (lines[..2].to_vec(), lines[2..lines.len() - 1].to_vec())
}

/// Number the entries again, 1 to n (a dropped or swapped entry then leaves a journal whose numbers are right).
fn renumber(body: &mut [String]) {
    for (i, l) in body.iter_mut().enumerate() {
        let mut t: Vec<&str> = l.split(' ').collect();
        let n = (i + 1).to_string();
        t[1] = &n;
        *l = t.join(" ");
    }
}

fn resealed(text: &str, edit: impl Fn(&mut Vec<String>)) -> String {
    let (head, mut body) = parts(text);
    edit(&mut body);
    let h: Vec<&str> = head.iter().map(|s| s.as_str()).collect();
    seal(&h, &body)
}

const WORLD: &str = r#"use std.env
use std.fs
use std.net
use std.proc
use std.rand
use std.task
use std.time
fn main() !async {
    let dir = env.args()[0]
    let path = "{dir}/note.txt"
    let _a = fs.write_text(path, "alpha\n")
    let _b = fs.append_text(path, "beta\n")
    print("note {fs.read_text(path).unwrap().trim().replace("\n", "|")}")
    let _c = fs.create_dir("{dir}/sub")
    let _d = fs.write_text("{dir}/sub/x.txt", "x")
    print("listed {fs.list_dir(dir).unwrap().len()}")
    print("exists {fs.exists(path)} {fs.exists("{dir}/none")}")
    let _e = fs.remove("{dir}/sub/x.txt")
    print("env {env.get("REC_WORLD").unwrap_or("unset")}")
    let t0 = time.now()
    time.sleep(time.Duration.from_millis(3))
    print("slept {time.now().since(t0).millis() >= 3} wall {time.unix_millis() > 1600000000000}")
    let r = rand.bytes(6)
    var sum = 0
    for b in r.to_list() {
        sum += b
    }
    print("rand {r.len()} {sum}")
    let l = net.listen("127.0.0.1", 0).unwrap()
    let port = l.port()
    task.scope(|s| {
        let _srv = s.spawn(|| {
            let c = l.accept().unwrap()
            let m = c.read().unwrap()
            let _w = c.write("echo:{m}")
            c.close()
        })
        let c = net.connect("127.0.0.1", port).unwrap()
        let _w = c.write("ping")
        print("reply {c.read().unwrap()}")
        c.close()
    })
    l.close()
    print("done")
    proc.exit(7)
}
"#;

#[test]
fn a_run_of_fs_net_time_rand_env_and_proc_replays_to_the_same_output() {
    let dir = scratch("record-world");
    put(&dir, "world.sq", WORLD);
    let work = dir.join("work");
    std::fs::create_dir(&work).unwrap();
    let (rec, _) = record_replay(&dir, "world.sq", &["work"], &[("REC_WORLD", "first")]);
    assert_eq!(rec.status, 7, "{}{}", rec.stdout, rec.stderr);
    assert!(rec.stdout.contains("note alpha|beta\n") && rec.stdout.contains("reply echo:ping") && rec.stdout.contains("env first"), "{}", rec.stdout);
    let j = journal(&dir, "j.rec");
    assert!(j.starts_with("SIQ-JOURNAL 1\nH compiler="), "{j}");
    for name in ["fs.sys_write", "fs.sys_read", "fs.sys_list_dir", "fs.exists", "env.sys_get", "time.sys_sleep", "net.sys_random", "net.sys_listen", "net.sys_connect", "net.sys_read_bytes", "net.sys_write", "proc.exit"] {
        assert!(j.contains(&format!(" {name} ")), "no `{name}` in the journal:\n{j}");
    }
    assert!(j.lines().last().unwrap().starts_with("Z "), "{j}");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(dir.join("j.rec")).unwrap().permissions().mode() & 0o777, 0o600);
    }
    // The replay needs neither the directory nor the environment variable nor a port: nothing of the recorded run is made again.
    std::fs::remove_dir_all(&work).unwrap();
    let rep = run(&dir, &["run", "world.sq", "--replay", "j.rec"], &[("REC_WORLD", "second")]);
    assert_eq!(rep.status, 7, "{}{}", rep.stdout, rep.stderr);
    assert_eq!(rep.stdout, rec.stdout);
    assert!(!work.exists(), "the replay wrote a file the recording wrote");
}

#[test]
fn net_fake_has_no_host_call_and_the_loopback_is_the_real_one() {
    let dir = scratch("record-fake");
    put(
        &dir,
        "fake.sq",
        r#"use std.net
use std.time
fn main() {
    let network = net.fake([("api.test:80", |req| "answer to {req}")])
    with net = network {
        let c = net.connect("api.test", 80).unwrap()
        let _w = c.write("GET")
        print("fake {c.read().unwrap()}")
    }
    print("end")
}
"#,
    );
    let (rec, rep) = record_replay(&dir, "fake.sq", &[], &[]);
    assert_eq!(rec.status, 0, "{}{}", rec.stdout, rec.stderr);
    assert_eq!(rep.status, 0, "{}{}", rep.stdout, rep.stderr);
    assert_eq!(rec.stdout, rep.stdout);
    let j = journal(&dir, "j.rec");
    // Only what crosses the border is in the journal: the fake network is the program's own code, so no socket call is.
    assert!(!j.contains("net.sys_connect") && !j.contains("net.sys_write"), "{j}");
    assert!(j.contains(" io.print "), "{j}");
}

#[test]
fn tasks_channels_threads_and_par_map_replay_in_the_recorded_order() {
    let dir = scratch("record-tasks");
    let corpus = common::root().join("compiler").join("tests").join("determinism");
    for name in ["tasks_channels", "spawn_thread", "par_helpers", "job_pool"] {
        std::fs::copy(corpus.join(format!("{name}.sq")), dir.join(format!("{name}.sq"))).unwrap();
        for _round in 0..2 {
            let (rec, rep) = record_replay(&dir, &format!("{name}.sq"), &[], &[]);
            assert_eq!(rec.status, 0, "{name}: {}{}", rec.stdout, rec.stderr);
            assert_eq!(rep.status, 0, "{name}: {}{}", rep.stdout, rep.stderr);
            assert_eq!(rec.stdout, rep.stdout, "{name}");
        }
    }
    // The scheduler's decision points are in the journal, and a replay that meets another one stops there: the order of tasks changed.
    let (rec, rep) = record_replay(&dir, "tasks_channels.sq", &[], &[]);
    assert_eq!((rec.status, rep.status), (0, 0));
    let text = journal(&dir, "j.rec");
    assert!(text.lines().any(|l| l.starts_with("S ")), "{text}");
    let bent = resealed(&text, |body| {
        let at = body.iter().position(|l| l.starts_with("S ")).unwrap();
        let mut t: Vec<String> = body[at].split(' ').map(|s| s.to_string()).collect();
        t[3] = "2".to_string();
        body[at] = t.join(" ");
    });
    put(&dir, "bent.rec", &bent);
    let o = run(&dir, &["run", "tasks_channels.sq", "--replay", "bent.rec"], &[]);
    assert_eq!(o.status, 4, "{}{}", o.stdout, o.stderr);
    assert!(o.stderr.contains("decision point 1 of the scheduler") && o.stderr.contains("the order in which tasks run or finish changed"), "{}", o.stderr);
}

const SLEEPER: &str = r#"use std.env
use std.time
fn main() {
    let n = env.get("REC_MS").unwrap_or("5").int_or(5)
    time.sleep(time.Duration.from_millis(n))
    print("slept {n}")
}
"#;

fn recorded_sleeper(tag: &str) -> (PathBuf, String) {
    let dir = scratch(tag);
    put(&dir, "sleeper.sq", SLEEPER);
    let (rec, rep) = record_replay(&dir, "sleeper.sq", &[], &[("REC_MS", "4")]);
    assert_eq!((rec.status, rep.status), (0, 0), "{}{}{}", rec.stdout, rec.stderr, rep.stderr);
    assert_eq!(rep.stdout, "slept 4\n");
    let j = journal(&dir, "j.rec");
    (dir, j)
}

fn replay_of(dir: &Path, text: &str) -> Out {
    put(dir, "edited.rec", text);
    run(dir, &["run", "sleeper.sq", "--replay", "edited.rec"], &[])
}

#[test]
fn the_replay_oracle_names_a_changed_argument_a_dropped_call_a_swapped_pair_and_an_extra_call() {
    let (dir, j) = recorded_sleeper("record-oracle");
    // An answer of the record changes (the environment said 9, not 4): the program asks the host for another sleep, and the replay says which call,
    // which entry, both digests and what it was asked.
    let o = replay_of(&dir, &resealed(&j, |b| {
        let at = b.iter().position(|l| l.contains(" env.sys_get ")).unwrap();
        b[at] = b[at].replace("\"4\"", "\"9\"");
    }));
    assert_eq!(o.status, 4, "{}{}", o.stdout, o.stderr);
    assert!(o.stderr.contains("replay stopped: entry 2, `time.sys_sleep` number 1: the arguments are not the recorded ones; recorded digest "), "{}", o.stderr);
    assert!(o.stderr.contains(", now ") && o.stderr.contains("arguments now (9000000)"), "{}", o.stderr);
    // A digest that is not the one of the arguments (the same effect from the other side).
    let o = replay_of(&dir, &resealed(&j, |b| {
        let at = b.iter().position(|l| l.contains(" time.sys_sleep ")).unwrap();
        let mut t: Vec<String> = b[at].split(' ').map(|s| s.to_string()).collect();
        t[4] = "0000000".to_string();
        b[at] = t.join(" ");
    }));
    assert_eq!(o.status, 4, "{}", o.stderr);
    assert!(o.stderr.contains("recorded digest 0000000, now "), "{}", o.stderr);
    // A call dropped (the entry of the sleep is gone and the others are numbered again): the program sleeps where the record prints.
    let o = replay_of(&dir, &resealed(&j, |b| {
        let at = b.iter().position(|l| l.contains(" time.sys_sleep ")).unwrap();
        b.remove(at);
        renumber(b);
    }));
    assert_eq!(o.status, 4, "{}", o.stderr);
    assert!(o.stderr.contains("the program called `time.sys_sleep` number 1") && o.stderr.contains("the record has `io.print` number 1"), "{}", o.stderr);
    // Two calls swapped.
    let o = replay_of(&dir, &resealed(&j, |b| {
        let at = b.iter().position(|l| l.contains(" env.sys_get ")).unwrap();
        b.swap(at, at + 1);
        renumber(b);
    }));
    assert_eq!(o.status, 4, "{}", o.stderr);
    assert!(o.stderr.contains("the record has `time.sys_sleep` number 1") || o.stderr.contains("a call was added, dropped, swapped or moved"), "{}", o.stderr);
    // An entry the program never asks for: the run ends with it unused. And a call the record has no entry for: the last entry is gone.
    let o = replay_of(&dir, &resealed(&j, |b| {
        let mut extra = b[0].clone();
        extra = extra.replace(" env.sys_args ", " env.sys_get ");
        b.push(extra);
        renumber(b);
    }));
    assert_eq!(o.status, 4, "{}", o.stderr);
    assert!(o.stderr.contains("the program ended with 1 entries of the record not used"), "{}", o.stderr);
    let o = replay_of(&dir, &resealed(&j, |b| {
        b.pop();
    }));
    assert_eq!(o.status, 4, "{}", o.stderr);
    assert!(o.stderr.contains("the program made a call the record does not have: `io.print` number 1"), "{}", o.stderr);
    // A changed program is a new journal: the header names both programs.
    put(&dir, "other.sq", &SLEEPER.replace("print(\"slept", "print(\"napped"));
    let o = run(&dir, &["run", "other.sq", "--replay", "j.rec"], &[]);
    assert_eq!(o.status, 2, "{}", o.stderr);
    assert!(o.stderr.contains("was recorded from another program (digest "), "{}", o.stderr);
}

#[test]
fn a_hostile_journal_is_refused_before_a_line_of_its_body_is_read() {
    let (dir, j) = recorded_sleeper("record-hostile");
    let refuse = |name: &str, bytes: &[u8], want: &str| {
        std::fs::write(dir.join(name), bytes).unwrap();
        let o = run(&dir, &["run", "sleeper.sq", "--replay", name], &[]);
        assert_eq!(o.status, 2, "{name}: {}{}", o.stdout, o.stderr);
        assert!(o.stderr.contains(want), "{name}: {}", o.stderr);
        assert!(o.stdout.is_empty(), "{name}: the program ran:\n{}", o.stdout);
        assert!(!o.stderr.contains("panic"), "{name}: {}", o.stderr);
    };
    // Cut anywhere: no end line, or a checksum that does not hold.
    for cut in [0, 5, 13, 40, j.len() / 2, j.len() - 70, j.len() - 3, j.len() - 1] {
        let o = {
            std::fs::write(dir.join("cut.rec"), &j.as_bytes()[..cut]).unwrap();
            run(&dir, &["run", "sleeper.sq", "--replay", "cut.rec"], &[])
        };
        assert_eq!(o.status, 2, "cut at {cut}: {}{}", o.stdout, o.stderr);
        assert!(o.stderr.starts_with("error: "), "cut at {cut}: {}", o.stderr);
    }
    // Two lines of the body exchanged, the end line left as it was.
    let mut lines: Vec<&str> = j.lines().collect();
    lines.swap(3, 4);
    refuse("swapped.rec", format!("{}\n", lines.join("\n")).as_bytes(), "was changed after it was written");
    // A bad header, an unknown format, a body that is garbage under a good header line, a binary file.
    refuse("magic.rec", b"hello world\nthis is not a journal\n", "does not begin with `SIQ-JOURNAL`");
    refuse("v2.rec", format!("SIQ-JOURNAL 2\n{}", &j[j.find('\n').unwrap() + 1..]).as_bytes(), "journal of format `2`");
    refuse("garbage.rec", b"SIQ-JOURNAL 2\n\xff\xfe C zz \x00\n", "not text");
    refuse("binary.rec", b"SIQ-JOURNAL 1\nH compiler=0.0.1\n\x01\x02\x03\n", "holds a byte that no line");
    // A line over the cap (17 MiB, checksum and count right): refused for its size, not decoded.
    let (head, _) = parts(&j);
    let h: Vec<&str> = head.iter().map(|s| s.as_str()).collect();
    let huge = format!("C 1 env.sys_args 1 0000000 R\"{}\"", "a".repeat(17 * 1024 * 1024));
    refuse("huge.rec", seal(&h, &[huge]).as_bytes(), "over the cap of a line");
    // A file over the cap (129 MiB, mostly a hole): refused for its size before it is read.
    let big = dir.join("big.rec");
    let f = std::fs::File::create(&big).unwrap();
    f.set_len(129 * 1024 * 1024).unwrap();
    drop(f);
    let o = run(&dir, &["run", "sleeper.sq", "--replay", "big.rec"], &[]);
    assert_eq!(o.status, 2, "{}", o.stderr);
    assert!(o.stderr.contains("over the cap of a journal"), "{}", o.stderr);
    // A journal that does not exist, and a file that is not a journal given to `--record`.
    let o = run(&dir, &["run", "sleeper.sq", "--replay", "nowhere.rec"], &[]);
    assert_eq!(o.status, 2, "{}", o.stderr);
    put(&dir, "keep.txt", "my notes\n");
    let o = run(&dir, &["run", "sleeper.sq", "--record", "keep.txt"], &[]);
    assert_eq!(o.status, 2, "{}", o.stderr);
    assert_eq!(journal(&dir, "keep.txt"), "my notes\n");
    let o = run(&dir, &["run", "sleeper.sq", "--record", "sleeper.sq"], &[]);
    assert_eq!(o.status, 2, "{}", o.stderr);
    assert!(journal(&dir, "sleeper.sq").starts_with("use std.env"));
}

#[test]
fn record_and_replay_do_not_go_together_and_not_with_sim_or_a_native_run() {
    let dir = scratch("record-refused");
    put(&dir, "sleeper.sq", SLEEPER);
    let o = run(&dir, &["run", "sleeper.sq", "--record", "a.rec", "--replay", "b.rec"], &[]);
    assert_eq!(o.status, 2, "{}", o.stderr);
    assert!(o.stderr.contains("do not go together"), "{}", o.stderr);
    let o = run(&dir, &["run", "sleeper.sq", "--sim", "--record", "a.rec"], &[]);
    assert_eq!(o.status, 2, "{}", o.stderr);
    assert!(o.stderr.contains("`--sim` is a mode of `siq test`"), "{}", o.stderr);
    // `--sim` after `--`, or without a journal, is the program's own argument as it was before.
    put(&dir, "args.sq", "use std.env\nfn main() {\n    print(env.args().join(\" \"))\n}\n");
    for a in [vec!["run", "args.sq", "--", "--sim", "x"], vec!["run", "args.sq", "--sim", "x"], vec!["run", "args.sq", "--record", "p.rec", "--", "--sim"]] {
        let o = run(&dir, &a, &[]);
        assert_eq!(o.status, 0, "{a:?}: {}{}", o.stdout, o.stderr);
        assert!(o.stdout.contains("--sim"), "{a:?}: {}", o.stdout);
    }
    let o = run(&dir, &["test", "sleeper.sq", "--sim", "--record", "a.rec"], &[]);
    assert_ne!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert!(o.stderr.contains("`--record`") && o.stderr.contains("siq run"), "{}", o.stderr);
    put(&dir, "child.sq", "use std.proc\nfn main() {\n    let _r = proc.run(\"echo\", [\"hi\"])\n}\n");
    let o = run(&dir, &["run", "child.sq", "--record", "c.rec"], &[]);
    assert_eq!(o.status, 2, "{}{}", o.stdout, o.stderr);
    assert!(o.stderr.contains("starts a program") && o.stderr.contains("no host to record"), "{}", o.stderr);
    assert!(!dir.join("c.rec").exists());
    let o = run(&dir, &["run", "sleeper.sq", "--record"], &[]);
    assert_eq!(o.status, 2, "{}", o.stderr);
}

const SECRETS: &str = r#"use std.env
use std.net
use std.rand
use std.secret
use std.task
fn main() !async {
    let e = secret.Secret.new(env.get("REC_CANARY").unwrap_or(""))
    let r = secret.Secret.new(rand.bytes(8))
    let l = net.listen("127.0.0.1", 0).unwrap()
    let port = l.port()
    task.scope(|s| {
        let _srv = s.spawn(|| {
            let c = l.accept().unwrap()
            let _w = c.write("SQ-NET-CANARY-9b2d71c4e0a8f635")
            c.close()
        })
        let c = net.connect("127.0.0.1", port).unwrap()
        let n = secret.Secret.new(c.read().unwrap())
        print("{e} {r} {n}")
        c.close()
    })
    l.close()
}
"#;

#[test]
fn a_secret_read_from_env_and_net_is_in_the_private_journal_and_in_no_output() {
    // 9.521: the journal keeps the answers of the host in the clear (a replay must serve the same bytes, and the host cannot know which bytes a
    // program will wrap in a `Secret`: the wrapper is made after the answer). The file is private; the output, the errors and the replay's
    // output never hold a secret, because `Secret` shows `<redacted>`.
    let dir = scratch("record-secret");
    put(&dir, "secrets.sq", SECRETS);
    let canary = "SQENV-5c1e8a07d3b94f26-LEAKED";
    let (rec, rep) = record_replay(&dir, "secrets.sq", &[], &[("REC_CANARY", canary)]);
    assert_eq!((rec.status, rep.status), (0, 0), "{}{}{}", rec.stdout, rec.stderr, rep.stderr);
    for (what, out) in [("record", &rec), ("replay", &rep)] {
        assert_eq!(out.stdout.trim(), "<redacted> <redacted> <redacted>", "{what}");
        for text in [&out.stdout, &out.stderr] {
            assert!(!text.contains(canary) && !text.contains("SQ-NET-CANARY"), "{what}: {text}");
        }
    }
    let j = journal(&dir, "j.rec");
    assert!(j.contains(canary), "the answer of `env` is in the journal in the clear");
    let net_hex: String = "SQ-NET-CANARY-9b2d71c4e0a8f635".bytes().map(|b| format!("{b:02x}")).collect();
    assert!(j.contains(&net_hex) || j.contains("SQ-NET-CANARY-9b2d71c4e0a8f635"), "the answer of the socket is in the journal in the clear:\n{j}");
    // Nothing in the journal but what the host said and what was asked: no path of this machine, no name of a person, no address of memory.
    assert!(j.is_ascii());
    // The replay of a journal does not contact the environment: the variable is gone and the output is the same.
    let again = run(&dir, &["run", "secrets.sq", "--replay", "j.rec"], &[]);
    assert_eq!(again.stdout, rec.stdout);
}

#[test]
fn what_could_differ_between_two_records_of_the_same_run_does_not_reach_the_journal() {
    let dir = scratch("record-leaks");
    // Hash seeds and the order of maps: a program that builds maps and sets and prints them in every way the library allows; two records are the
    // same bytes (no address, no seed, no order of insertion that a hash decides is in the journal).
    put(
        &dir,
        "maps.sq",
        r#"use std.env
fn main() {
    var m:Map[Str,Int] = Map.new()
    var s:Set[Int] = Set.new()
    for i in 0..50 {
        m.insert("key{i * 7 % 50}", i)
        s.insert(i * 13 % 31)
    }
    print("map {m.len()} {m.keys().len()} set {s.len()}")
    print("args {env.args().len()}")
    print("env {env.get("REC_LEAK").unwrap_or("-")}")
}
"#,
    );
    let (a, _) = record_replay(&dir, "maps.sq", &["x"], &[("REC_LEAK", "v")]);
    let first = journal(&dir, "j.rec");
    let (b, _) = record_replay(&dir, "maps.sq", &["x"], &[("REC_LEAK", "v")]);
    assert_eq!((a.status, b.status), (0, 0), "{}{}", a.stderr, b.stderr);
    assert_eq!(first, journal(&dir, "j.rec"), "two records of a run that reads no clock are not the same bytes");
    // The system time zone is read through the host (`TZ`, the zone files), so it is in the journal and the replay does not look at the machine:
    // a replay under another zone prints the zone of the recording.
    put(
        &dir,
        "zone.sq",
        r#"use std.env
use std.tz
fn main() {
    let z = tz.local_with(env.get("TZ"), "/etc/localtime", "/etc/timezone", tz.system_dirs()).unwrap()
    print("offset {z.offset_at(0)}")
}
"#,
    );
    let rec = run(&dir, &["run", "zone.sq", "--record", "z.rec"], &[("TZ", "JST-9")]);
    assert_eq!(rec.status, 0, "{}{}", rec.stdout, rec.stderr);
    assert_eq!(rec.stdout, "offset 32400\n");
    let rep = run(&dir, &["run", "zone.sq", "--replay", "z.rec"], &[("TZ", "UTC")]);
    assert_eq!(rep.stdout, "offset 32400\n", "{}", rep.stderr);
    assert!(journal(&dir, "z.rec").contains("env.sys_get"));
}

#[test]
fn the_journal_of_a_server_of_a_hundred_requests_is_small() {
    let dir = scratch("record-server");
    put(
        &dir,
        "server.sq",
        r#"use std.net
use std.task
fn main() !async {
    let l = net.listen("127.0.0.1", 0).unwrap()
    let port = l.port()
    var total = 0
    task.scope(|s| {
        let _srv = s.spawn(|| {
            for _i in 0..100 {
                let c = l.accept().unwrap()
                let m = c.read().unwrap()
                let _w = c.write("reply to {m}")
                c.close()
            }
        })
        for i in 0..100 {
            let c = net.connect("127.0.0.1", port).unwrap()
            let _w = c.write("request {i}")
            total += c.read().unwrap().byte_len()
            c.close()
        }
    })
    print("total {total}")
}
"#,
    );
    let (rec, rep) = record_replay(&dir, "server.sq", &[], &[]);
    assert_eq!((rec.status, rep.status), (0, 0), "{}{}{}", rec.stdout, rec.stderr, rep.stderr);
    assert_eq!(rec.stdout, rep.stdout);
    let j = journal(&dir, "j.rec");
    let entries = j.lines().filter(|l| l.starts_with("C ") || l.starts_with("S ")).count();
    // The digest of the arguments is 9 bytes of a line (a space and 7 digits, or `-`): what it costs, measured, not assumed.
    let digests: usize = j.lines().filter(|l| l.starts_with("C ")).map(|l| 1 + l.split(' ').nth(4).unwrap().len()).sum();
    eprintln!("server of 100 requests: {} bytes, {entries} entries, the digests are {digests} bytes ({}%)", j.len(), 100 * digests / j.len());
    assert!(j.len() < 1_000_000 / 10, "{} bytes for 100 requests", j.len());
    assert!(4 * digests < j.len() - digests, "the argument digests are {digests} bytes of {}", j.len());
}

#[test]
fn every_program_of_the_determinism_corpus_replays_and_every_mutant_of_its_journal_is_caught() {
    // 9.364 and 9.550: the corpus of 9.355 (programs that read the clock, the random source, files, sockets and the environment), each recorded and
    // replayed to the same output and status, then three mutants of its journal made by someone who can recompute the end line: one entry dropped,
    // two entries of different calls swapped, the argument digest of one entry changed. Each must stop at the first difference (status 4).
    let dir = scratch("record-corpus");
    let corpus = common::root().join("compiler").join("tests").join("determinism");
    let mut names: Vec<String> = std::fs::read_dir(&corpus).unwrap().filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().to_string()).filter(|n| n.ends_with(".sq") && !n.ends_with("_sim.sq") && n != "proc_child.sq").collect();
    names.sort();
    let (mut replayed, mut skipped, mut mutants) = (0, 0, 0);
    for name in &names {
        std::fs::copy(corpus.join(name), dir.join(name)).unwrap();
        let rec = run(&dir, &["run", name, "--record", "c.rec"], &[]);
        if rec.status == 2 || rec.stderr.contains("has no `fn main`") {
            skipped += 1;
            continue;
        }
        let rep = run(&dir, &["run", name, "--replay", "c.rec"], &[]);
        assert_eq!(rep.status, rec.status, "{name}: {}{}", rep.stdout, rep.stderr);
        assert_eq!(rep.stdout, rec.stdout, "{name}");
        let first = |o: &Out| o.stderr.lines().find(|l| l.starts_with("error")).unwrap_or("").to_string();
        assert_eq!(first(&rep), first(&rec), "{name}");
        replayed += 1;
        let text = journal(&dir, "c.rec");
        let (_, body) = parts(&text);
        let calls: Vec<usize> = (0..body.len()).filter(|i| body[*i].starts_with("C ")).collect();
        let check = |what: &str, edited: String| {
            put(&dir, "m.rec", &edited);
            let o = run(&dir, &["run", name, "--replay", "m.rec"], &[]);
            assert_eq!(o.status, 4, "{name}, mutant `{what}` was not caught:\n{}{}", o.stdout, o.stderr);
            assert!(o.stderr.contains("replay stopped: "), "{name}: {}", o.stderr);
        };
        if calls.len() >= 3 {
            let mid = calls[calls.len() / 2];
            check("an entry dropped", resealed(&text, |b| {
                b.remove(mid);
                renumber(b);
            }));
            mutants += 1;
            if let Some(i) = (0..body.len() - 1).find(|i| {
                let (a, b): (Vec<&str>, Vec<&str>) = (body[*i].split(' ').collect(), body[*i + 1].split(' ').collect());
                a[0] == "C" && b[0] == "C" && a[2] != b[2]
            }) {
                check("two entries swapped", resealed(&text, |b| {
                    b.swap(i, i + 1);
                    renumber(b);
                }));
                mutants += 1;
            }
            if let Some(i) = calls.iter().copied().find(|i| body[*i].split(' ').nth(4).unwrap() != "-") {
                check("an argument digest changed", resealed(&text, |b| {
                    let mut t: Vec<String> = b[i].split(' ').map(|s| s.to_string()).collect();
                    t[4] = if t[4] == "0000000" { "1111111".to_string() } else { "0000000".to_string() };
                    b[i] = t.join(" ");
                }));
                mutants += 1;
            }
        }
    }
    eprintln!("corpus: {replayed} programs recorded and replayed, {skipped} skipped, {mutants} mutants caught");
    assert!(replayed >= 15 && mutants >= 30, "{replayed} replayed, {mutants} mutants");
}

#[test]
fn a_different_file_name_and_an_answer_of_the_wrong_shape_stop_cleanly() {
    let dir = scratch("record-name");
    put(&dir, "name.sq", "use std.env\nuse std.fs\nfn main() {\n    let name = env.args()[0]\n    print(\"{name} {fs.exists(name)} {fs.read_text(name).is_ok()}\")\n}\n");
    put(&dir, "here.txt", "x");
    let rec = run(&dir, &["run", "name.sq", "--record", "n.rec", "--", "here.txt"], &[]);
    assert_eq!(rec.stdout, "here.txt true true\n", "{}", rec.stderr);
    let j = journal(&dir, "n.rec");
    // The answer of `env.args` is edited (another file name): the next call has other arguments, and the replay names the call and the name.
    let other = resealed(&j, |b| b[0] = b[0].replace("\"here.txt\"", "\"there.txt\""));
    put(&dir, "other.rec", &other);
    let o = run(&dir, &["run", "name.sq", "--replay", "other.rec"], &[]);
    assert_eq!(o.status, 4, "{}{}", o.stdout, o.stderr);
    assert!(o.stderr.contains("`fs.exists` number 1: the arguments are not the recorded ones") && o.stderr.contains("arguments now (\"there.txt\")"), "{}", o.stderr);
    // An answer that is well formed and of the wrong shape (a number for a pair): the program that asked ends as it would for any odd answer of a
    // host, with an error and no crash of the compiler; the replay does not hang.
    let shaped = resealed(&j, |b| {
        let at = b.iter().position(|l| l.contains(" fs.sys_read ")).unwrap();
        let mut t: Vec<String> = b[at].split(' ').map(|s| s.to_string()).collect();
        t[5] = "Ri5".to_string();
        b[at] = t.join(" ");
    });
    put(&dir, "shaped.rec", &shaped);
    let o = run(&dir, &["run", "name.sq", "--replay", "shaped.rec"], &[]);
    assert!(o.status == 101 || o.status == 4, "{}{}", o.stdout, o.stderr);
    assert!(!o.stderr.contains("panicked") && !o.stderr.contains("internal error"), "{}", o.stderr);
}
