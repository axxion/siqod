//! The second lowering that finds the `defer`s a cancel skips (W0026, `cancelwarn.sq`) is made only for a program whose own code defers something a cancel could
//! skip (9.807): the words in a comment or a text do not count, nor does the end of `with fs = fake { }`, which puts a value back and never waits. It was a third of
//! `siq check` of the compiler, whose text holds every word there is. `siq build --time-passes` (hidden) counts the lowerings of the program.

mod common;

use std::process::Command;

/// The number of lowerings and whether W0026 is reported.
fn lowerings(tag: &str, src: &str) -> (u32, bool) {
    let dir = common::scratch(tag);
    std::fs::write(dir.join("m.sq"), src).unwrap();
    let o = common::output_within(Command::new(common::siq()).current_dir(&dir).args(["build", "--time-passes", "-o", "m.exe", "m.sq"])).unwrap();
    let out = format!("{}{}", common::text(&o.stdout), common::text(&o.stderr));
    assert!(o.status.success(), "{out}");
    let line = out.lines().find_map(|l| l.trim().strip_prefix("lowerings of the program: ")).unwrap_or_else(|| panic!("no counter:\n{out}"));
    (line.trim().parse().unwrap(), out.contains("W0026"))
}

#[test]
fn words_in_a_comment_or_a_text_lower_once() {
    let src = "// defer it, then cancel\nfn main(){\nprint(\"defer, cancel, with a deadline\")\n}\n";
    assert_eq!(lowerings("skipped-gate-text", src), (1, false));
}

#[test]
fn the_end_of_a_fake_lowers_once() {
    // Every module a fake can stand for: their `exit` is the library's.
    let src = "use std.fs\nuse std.net\nuse std.time\nuse std.rand\n// cancel\nfn main(){\nwith fs=fs.memory(){\nwith net=net.fake([]){\nwith time=time.fixed(5){\nwith rand=rand.seeded(1){\nlet _t=time.now()\nprint(\"hi\")\n}\n}\n}\n}\n}\n";
    assert_eq!(lowerings("skipped-gate-fake", src), (1, false));
}

#[test]
fn a_defer_that_can_wait_is_still_found() {
    let src = "use std.task\nfn work(done:task.Channel[Int],never:task.Channel[Int]){\ndefer done.send(1)\nlet _x=never.recv()\n}\nfn main(){\nlet done:task.Channel[Int]=task.channel()\nlet never:task.Channel[Int]=task.channel()\ntask.scope(|s|{\nlet h=s.spawn(||work(done,never))\ntask.yield_now()\nh.cancel()\n})\n}\n";
    // One for the warning, one for the build, and one more since the program cancels: its `defer`s get their landing pads.
    assert_eq!(lowerings("skipped-gate-defer", src), (3, true));
}
