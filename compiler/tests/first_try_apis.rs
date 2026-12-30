//! 9.898: what a model wrote first and got wrong with only the core to read, in the forty-task run: each mistake gets an
//! answer that says what to write, and what the answers and the core's new line show compiles and runs. Also a `use std.X` in
//! one file of a package does not take the module that needs no `use` away from the others.
mod common;
use std::path::PathBuf;

fn file(tag: &str, src: &str) -> PathBuf {
    let dir = common::scratch(tag);
    std::fs::write(dir.join("t.sq"), src).unwrap();
    dir
}

/// `siq check` fails and its output holds every part of `want`; `no_fix` parts are not in it.
#[track_caller]
fn hint(tag: &str, src: &str, want: &[&str], unwanted: &[&str]) {
    let o = common::siq_in(&file(tag, src), &["check", "t.sq"]);
    assert_ne!(o.status, 0, "{tag}: the program compiled");
    let text = format!("{}{}", o.stdout, o.stderr);
    for w in want {
        assert!(text.contains(w), "{tag}: no `{w}` in\n{text}");
    }
    for w in unwanted {
        assert!(!text.contains(w), "{tag}: `{w}` in\n{text}");
    }
}

#[test]
fn a_regex_function_of_another_library() {
    hint("ft_captures", "fn f(s:Str)->Opt[Str]{\nlet g=regex.captures(\"a\",s)?\nsome(g)\n}\nprint(f(\"a\").show())\n", &["E0209", "regex.compile(pat).unwrap().find(text)", "m.group(1)"], &["fix (guess): replace"]);
}

#[test]
fn a_directory_test_is_not_offered_list_dir() {
    hint("ft_isdir", "print(fs.is_dir(\"x\"))\n", &["E0209", "fs.metadata(path)", "is_dir"], &["list_dir"]);
}

#[test]
fn members_of_library_types() {
    hint("ft_has", "let a=cli.parse([\"--x  X\"],args()).unwrap()\nprint(a.has(\"x\"))\n", &["replace `has` at 2:9 with `flag`"], &[]);
    hint("ft_query", "fn f(r:http.Request)->Str{\nr.query_param(\"n\")\n}\nprint(f(http.Request{method:\"GET\",path:\"/\",query:\"\",headers:[],body:\"\".to_bytes()}))\n", &["url.query(req.query)"], &[]);
    hint("ft_text", "let b=base64.decode(\"aGk=\").unwrap()\nprint(b.text())\n", &["already a `Str`"], &[]);
    hint("ft_groups", "let r=regex.compile(\"a\").unwrap()\nprint(r.group_count())\n", &["re.groups-1", "re.names()"], &[]);
    hint("ft_add", "let d=date.parse(\"2026-01-01\").unwrap()\nprint(d.add_seconds(1).iso())\n", &["with `plus`"], &[]);
    hint("ft_date_plus", "let d=date.parse(\"2026-01-01\").unwrap()\nprint((d+1).iso())\n", &["d.plus(secs)"], &["impl Add for"]);
    hint("ft_fserr", "print(fs.Err.InvalidInput.text())\n", &["fs.Err.Other(path,\"why\")"], &[]);
}

#[test]
fn results_of_task_functions() {
    hint("ft_select", "fn f()->Int!async{\nlet c=task.channel()\nc.send(1)\nlet(_i,v)=task.select([c])\nv\n}\nprint(f())\n", &["E0400", "x.unwrap()"], &[]);
    hint("ft_deadline", "fn f()->Int!async{\nmatch task.with_deadline(5,||1){\nTimedOut=>0\n_=>1\n}\n}\nprint(f())\n", &["E0409", "with `err(_)`"], &[]);
    hint(
        "ft_fail_fast",
        "fn f()->Res[Int,Str]!async{\ntask.scope_fail_fast(|s|{\nlet j=s.spawn(||ok(1))\nlet v:Int=j.join()?\nok(v)\n})\n}\nprint(f().unwrap())\n",
        &["job.join().unwrap_or(0)"],
        &["insert `some(`"],
    );
    hint("ft_wrap", "fn f()->Opt[Int]{\nlet r:Res[Int,Str]=ok(1)\nr\n}\nprint(f().show())\n", &["E0400"], &["insert `some(`"]);
}

#[test]
fn a_question_mark_on_nothing_is_dropped_by_the_fix() {
    let dir = file("ft_unit", "fn g(){\n}\nfn f()->Res[Int,Str]{\ng()?\nok(1)\n}\nprint(f().unwrap())\n");
    let o = common::siq_in(&dir, &["check", "t.sq"]);
    assert!(o.stdout.contains("drop the `?`") || o.stderr.contains("drop the `?`"), "{}{}", o.stdout, o.stderr);
    let f = common::siq_in(&dir, &["fix", "t.sq"]);
    assert_eq!(f.status, 0, "{}{}", f.stdout, f.stderr);
    assert!(std::fs::read_to_string(dir.join("t.sq")).unwrap().contains("g()\n"), "the `?` is still there");
}

#[test]
fn cli_parse_says_that_the_spec_comes_first() {
    hint("ft_parse1", "let a=cli.parse(args()).unwrap()\nprint(a.flag(\"x\"))\n", &["E0404", "`cli.parse` takes 2 arguments", "the spec comes first"], &["todo()"]);
    let o = common::interp("match cli.parse([\"--end\",\"10\"],[\"--end N  x\"]){\nok(_)=>print(\"ok\")\nerr(e)=>print(e)\n}\n").unwrap();
    assert!(o.contains("spec line `10` names no option") && o.contains("spec first"), "{o}");
}

/// What the hints and the line of the core say to write compiles and runs.
#[test]
fn the_library_calls_the_core_shows_run() {
    let src = r#"fn opts(argv:List[Str])->Res[Str,Str]{
let v=cli.parse(["--n N  help"],argv)?.get("n")
let f=cli.parse(["--v  help"],[])?.flag("v")
ok("{v.show()} {f}")
}
fn group(s:Str)->Res[Str,Str]{
let m=regex.compile("(b)")?.find(s).ok_or("none")?
ok(m.group(1))
}
fn tasks(xs:List[Int])->Str!async{
let c=task.channel()
c.send(1)
let(_i,v)=task.select([c]).unwrap()
let d=match task.with_deadline(10,||1){
ok(_)=>"in time"
err(_)=>"late"
}
let s=task.scope_fail_fast(|s|{
var jobs=[]
for x in xs{
jobs.push(s.spawn(||if x<0{err("negative")}else{ok(x*2)}))
}
var sum=0
for job in jobs{
sum+=job.join().unwrap_or(0)
}
sum
})
"{v} {d} {s.show()}"
}
fn query(q:Str)->Str{
var out=""
for(k,v) in url.query(q){
out+="{k}={v};"
}
out
}
print(opts(["--n","3"]).unwrap())
print(group("abc").unwrap())
print(tasks([1,2]))
print(query("a=1&b=x+y"))
print(fs.metadata(".").map(_.is_dir).unwrap_or(false))
print(fs.Err.Other("p","why").text())
print(date.parse("2026-01-01").unwrap().plus(date.duration("PT2H").unwrap()).iso())
"#;
    let want = "some(\"3\") false\nb\n1 in time ok(6)\na=1;b=x y;\ntrue\np: why\n2026-01-01T02:00:00Z\n";
    assert_eq!(common::interp(src).unwrap(), want);
}

/// Item 2 of 9.898: `use std.X` written in one file of a package used to make `X.` unknown in every file that did not write it.
#[test]
fn a_use_in_one_file_does_not_take_the_module_from_the_others() {
    let dir = common::scratch("ft_use");
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(dir.join("siq.toml"), "[package]\nname = \"p\"\nversion = \"0.1.0\"\nedition = \"2027\"\n[caps]\nallow = [\"io\", \"fs\", \"env\", \"time\", \"async\", \"net\"]\n").unwrap();
    // `a` writes the imports, `b` and `main` write none; `c` imports the same module under another name.
    std::fs::write(dir.join("src/a.sq"), "use std.fs\nuse std.time\nuse std.task\nuse std.regex\npub fn f()->Str!fs!time!async{\ntask.sleep(1)\n\"{fs.exists(\"siq.toml\")} {time.unix_millis()>0} {regex.compile(\"a\").is_ok()}\"\n}\n").unwrap();
    std::fs::write(dir.join("src/b.sq"), "pub fn g()->Str!fs!time!async{\ntask.sleep(1)\n\"{fs.exists(\"nope\")} {time.unix_millis()>0} {regex.compile(\"(\").is_ok()}\"\n}\n").unwrap();
    std::fs::write(dir.join("src/c.sq"), "use std.fs as files\npub fn h()->Bool!fs{\nfiles.exists(\"siq.toml\")\n}\n").unwrap();
    std::fs::write(dir.join("src/n.sq"), "use std.net\npub fn k()->Bool!net{\nnet.connect(\"127.0.0.1\",1).is_err()\n}\n").unwrap();
    std::fs::write(dir.join("src/m.sq"), "pub fn k2()->Bool!net{\nnet.connect(\"127.0.0.1\",1).is_err()\n}\n").unwrap();
    std::fs::write(dir.join("src/main.sq"), "use pkg.a\nuse pkg.b\nuse pkg.c\nuse pkg.n\nuse pkg.m\nfn main(){\nprint(a.f())\nprint(b.g())\nprint(c.h())\nprint(fs.exists(\"siq.toml\"))\n}\n").unwrap();
    let o = common::siq_in(&dir, &["run"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert_eq!(o.stdout, "true true true\nfalse true false\ntrue\ntrue\n");
}

/// The same where the root file writes the `use`, plainly or under another name: the other files still need none.
#[test]
fn a_use_in_the_root_file_leaves_the_others_their_module() {
    for (tag, root_use, call) in [("ft_root", "use std.fs", "fs"), ("ft_root_as", "use std.fs as files", "files")] {
        let dir = common::scratch(tag);
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(dir.join("siq.toml"), "[package]\nname = \"p\"\nversion = \"0.1.0\"\nedition = \"2027\"\n[caps]\nallow = [\"io\", \"fs\"]\n").unwrap();
        std::fs::write(dir.join("src/b.sq"), "pub fn g()->Bool!fs{\nfs.exists(\"siq.toml\")\n}\n").unwrap();
        std::fs::write(dir.join("src/main.sq"), format!("{root_use}\nuse pkg.b\nfn main(){{\nprint(b.g())\nprint({call}.exists(\"nope\"))\n}}\n")).unwrap();
        let o = common::siq_in(&dir, &["run"]);
        assert_eq!(o.status, 0, "{tag}: {}{}", o.stdout, o.stderr);
        assert_eq!(o.stdout, "true\nfalse\n", "{tag}");
    }
}
