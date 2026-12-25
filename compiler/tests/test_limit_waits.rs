//! 9.1077: a run or a test whose time is up says where it was (the hung line and the lines that led to it) and where every task
//! waits, also where a sleeping task keeps a deadlock from being found (`--timeout`, on the interpreter).

mod common;

const HANG: &str = "fn step(n: Int) -> Int {\n    var i = n\n    while i > 0 {\n        i = i + 1 - 1\n    }\n    i\n}\ntest \"asili\" {\n    assert step(3) == 0\n}\n";

const STUCK: &str = "use std.task\nfn stuck(ch: task.Channel[Int]) -> Int !async {\n    ch.recv().unwrap_or(0)\n}\nfn beat() !async {\n    loop {\n        task.sleep(200)\n    }\n}\nfn both() !async !stdio {\n    let ch: task.Channel[Int] = task.channel()\n    task.scope(|s| {\n        s.spawn(|| beat())\n        let h = s.spawn(|| stuck(ch))\n        print(h.join())\n    })\n}\n";

fn has(text: &str, parts: &[&str]) {
    for p in parts {
        assert!(text.contains(p), "no `{p}` in:\n{text}");
    }
}

#[test]
fn a_test_out_of_time_names_the_hung_line_and_the_test_line() {
    let work = common::program("hang.sq", HANG);
    let o = common::siq_in(&work, &["test", "--timeout", "2", "hang.sq"]);
    let all = format!("{}{}", o.stdout, o.stderr);
    assert_eq!(o.status, 1, "{all}");
    has(&all, &["limit of 2 s", "hang.sq:3:", "(in step)", "hang.sq:9:"]);
}

#[test]
fn a_test_out_of_time_names_every_waiting_task() {
    let src = format!("{STUCK}test \"stuck\" {{\n    both()\n}}\n");
    let work = common::program("stuck.sq", &src);
    let o = common::siq_in(&work, &["test", "--timeout", "2", "stuck.sq"]);
    let all = format!("{}{}", o.stdout, o.stderr);
    assert_eq!(o.status, 1, "{all}");
    has(&all, &["limit of 2 s", "waiting: task ", "stuck.sq:3:", "(in stuck)", "stuck.sq:7:", "(in beat)", "stuck.sq:15:"]);
}

#[test]
fn a_run_out_of_time_says_the_same() {
    let src = format!("{STUCK}fn main() {{\n    both()\n}}\n");
    let work = common::program("stuckrun.sq", &src);
    let o = common::siq_in(&work, &["run", "stuckrun.sq", "--timeout", "2"]);
    assert_eq!(o.status, 101, "{}", o.stderr);
    has(&o.stderr, &["error: the program ran longer than its limit of 2 s", "waiting: task ", "(in stuck)", "stuckrun.sq:3:", "(in beat)"]);
    let work = common::program("hangrun.sq", &HANG.replace("test \"asili\" {\n    assert step(3) == 0\n}", "fn main() {\n    print(step(3))\n}"));
    let o = common::siq_in(&work, &["run", "hangrun.sq", "--timeout=2"]);
    assert_eq!(o.status, 101, "{}", o.stderr);
    has(&o.stderr, &["ran longer", "in step at hangrun.sq:", "in main at hangrun.sq:9"]);
}
