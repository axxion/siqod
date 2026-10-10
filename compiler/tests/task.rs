//! Structured concurrency (`std.task`) on the interpreter.

use siqod::driver;
use siqod::interp::Interp;
use siqod::lower::Options;
use siqod::source::SourceFile;

fn run(src: &'static str) -> Result<String, String> {
    driver::with_big_stack(move || {
        let file = SourceFile::new("t.sq", src);
        let mut diags = vec![];
        let Some((prog, cx)) = driver::build(&file, &mut diags, Options::default()) else {
            panic!("{}", siqod::diag::render_human(&diags, &file));
        };
        let mut it = Interp::new(&prog, &cx);
        let r = it.call(prog.main.unwrap(), vec![]);
        let out = it.out.borrow().clone();
        r.map(|_| out).map_err(|t| t.msg)
    })
}

fn codes(src: &str) -> Vec<&'static str> {
    let file = SourceFile::new("t.sq", src);
    let mut diags = vec![];
    driver::check(&file, &mut diags);
    diags.iter().map(|d| d.code).collect()
}

#[test]
fn scopes_spawn_and_join() {
    assert_eq!(run("use std.io\nuse std.task\n\nfn work(n: Int) -> Int {\n    n * n\n}\n\npub fn main() !io !async {\n    let total = task.scope(|s| {\n        let handles = [1, 2, 3].map(|n| s.spawn(|| work(n)))\n        handles.map(|h| h.join()).sum()\n    })\n    io.print(\"{total}\")\n}\n").unwrap(), "14\n");
}

/// Channels carry values in order; tasks take turns at every wait, the same way each run.
#[test]
fn channels_and_turns() {
    assert_eq!(run("use std.io\nuse std.task\n\npub fn main() !io !async {\n    // A producer and a consumer through a channel.\n    let ch: task.Channel[Int] = task.channel()\n    let sum = task.scope(|s| {\n        let consumer = s.spawn(|| {\n            var total = 0\n            loop {\n                match ch.recv() {\n                    some(n) => total += n\n                    none => break\n                }\n            }\n            total\n        })\n        for i in 1..=10 {\n            ch.send(i)\n        }\n        ch.close()\n        consumer.join()\n    })\n    io.print(\"sum {sum}\")\n    // Turns: tasks interleave at each yield, in a fixed order.\n    let log: task.Channel[Str] = task.channel()\n    task.scope(|s| {\n        for name in [\"a\", \"b\"] {\n            let _h = s.spawn(|| {\n                for i in 0..3 {\n                    log.send(\"{name}{i}\")\n                    task.yield_now()\n                }\n            })\n        }\n    })\n    log.close()\n    var order: List[Str] = []\n    loop {\n        match log.recv() {\n            some(x) => order.push(x)\n            none => break\n        }\n    }\n    io.print(order.join(\" \"))\n}\n").unwrap(), "sum 55\na0 b0 a1 b1 a2 b2\n");
}

#[test]
fn deadlocks_and_failures_are_reported() {
    assert_eq!(run("use std.task\npub fn main() !async {\n    let ch: task.Channel[Int] = task.channel()\n    let _x = ch.recv()\n}\n").unwrap_err(), "deadlock: every task is waiting");
    assert_eq!(run("use std.io\nuse std.task\npub fn main() !io !async {\n    let r = task.scope(|s| {\n        let h = s.spawn(|| {\n            let xs: List[Int] = []\n            xs[3]\n        })\n        h.join()\n    })\n    io.print(\"{r}\")\n}\n").unwrap_err(), "index 3 out of bounds for length 0");
}

#[test]
fn effects_flow_through_tasks() {
    // Starting tasks needs `!async`; the task body's effects are the caller's.
    assert_eq!(codes("use std.task\npub fn f() -> Int {\n    task.scope(|_s| 1)\n}\n"), vec!["E0440"]);
    assert_eq!(codes("use std.io\nuse std.task\npub fn f() !async {\n    task.scope(|s| {\n        let _h = s.spawn(|| io.print(\"x\"))\n    })\n}\n"), vec!["E0440"]);
    assert!(codes("use std.io\nuse std.task\npub fn f() !io !async {\n    task.scope(|s| {\n        let _h = s.spawn(|| io.print(\"x\"))\n    })\n}\n").is_empty());
}

/// `select` takes from the first ready channel and ends when all are closed
/// and empty; `par_map` keeps the order of its input.
#[test]
fn select_and_par_map() {
    assert_eq!(run("use std.io\nuse std.task\n\npub fn main() !io !async {\n    // Two producers; the consumer reads whichever has a value, first channel first.\n    let evens: task.Channel[Int] = task.channel()\n    let odds: task.Channel[Int] = task.channel()\n    let log = task.scope(|s| {\n        let _e = s.spawn(|| {\n            for i in 0..3 {\n                evens.send(i * 2)\n                task.yield_now()\n            }\n            evens.close()\n        })\n        let _o = s.spawn(|| {\n            for i in 0..3 {\n                odds.send(i * 2 + 1)\n                task.yield_now()\n            }\n            odds.close()\n        })\n        var seen: List[Str] = []\n        loop {\n            match task.select([evens, odds]) {\n                some((from, n)) => seen.push(\"{from}:{n}\")\n                none => break\n            }\n        }\n        seen.join(\" \")\n    })\n    io.print(log)\n    let squares = task.par_map([1, 2, 3, 4, 5], |n| n * n)\n    io.print(\"{squares.join(\",\")}\")\n    let words = task.par_map([\"a\", \"bb\", \"ccc\"], |w| w.len())\n    io.print(\"{words.sum()}\")\n}\n").unwrap(), "0:0 1:1 0:2 1:3 0:4 1:5\n1,4,9,16,25\n6\n");
}

/// Waiting in `select` with nothing able to send is a deadlock.
#[test]
fn select_deadlock() {
    let src = "use std.task\npub fn main() !async {\n    let a: task.Channel[Int] = task.channel()\n    let b: task.Channel[Int] = task.channel()\n    let _x = task.select([a, b])\n}\n";
    assert_eq!(run(src).unwrap_err(), "deadlock: every task is waiting");
}
