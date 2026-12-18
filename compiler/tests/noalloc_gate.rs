//! The second lowering of the `!noalloc` proof (9.332) is made only for a program that carries the bound on something: a function or method that says
//! `!noalloc`, a `noalloc { }` block or a closure written where a `!noalloc` function type is expected. The word in a comment or in a text does not
//! count. `siq build --time-passes` (hidden) counts the lowerings of the program.

mod common;

use std::process::Command;

fn lowerings(tag: &str, src: &str) -> u32 {
    let dir = common::scratch(tag);
    std::fs::write(dir.join("m.sq"), src).unwrap();
    let o = common::output_within(Command::new(common::siq()).current_dir(&dir).args(["build", "--time-passes", "-o", "m.exe", "m.sq"])).unwrap();
    let out = format!("{}{}", common::text(&o.stdout), common::text(&o.stderr));
    assert!(o.status.success(), "{out}");
    let line = out.lines().find_map(|l| l.trim().strip_prefix("lowerings of the program: ")).unwrap_or_else(|| panic!("no counter:\n{out}"));
    line.trim().parse().unwrap()
}

#[test]
fn the_word_in_a_comment_or_a_text_lowers_once() {
    assert_eq!(lowerings("noalloc-gate-text", "// noalloc, nopanic\nfn main(){\nlet s=\"a !noalloc function\"\nprint(s)\n}\n"), 1);
}

#[test]
fn a_function_a_block_or_a_closure_with_the_bound_lowers_twice() {
    assert_eq!(lowerings("noalloc-gate-fn", "fn add(a:Int,b:Int)->Int!noalloc{\na+b\n}\nfn main(){\nprint(\"{add(1,2)}\")\n}\n"), 2);
    assert_eq!(lowerings("noalloc-gate-block", "fn main(){\nvar t=0\nnoalloc {\nt+=1\n}\nprint(\"{t}\")\n}\n"), 2);
    assert_eq!(
        lowerings("noalloc-gate-closure", "fn twice(f:|Int|->Int!noalloc,x:Int)->Int!noalloc{\nf(f(x))\n}\nfn main(){\nprint(\"{twice(|a|a+1,1)}\")\n}\n"),
        2
    );
}
