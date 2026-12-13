//! 9.535: `Rw.update_columns` changes some columns of a row. A database made by SQLite (Python's `sqlite3`) is opened by a Siqod program, three
//! columns are changed in turn (alone, inside a transaction, refused by a constraint), and Python reads the file again: the changed values, the
//! values that were not named, `integrity_check` and an index that SQLite uses.

mod common;

use std::process::Command;

fn python() -> Option<String> {
    for cmd in ["python3", "python"] {
        if Command::new(cmd).args(["-I", "-c", "import sqlite3"]).output().is_ok_and(|o| o.status.success()) {
            return Some(cmd.to_string());
        }
    }
    None
}

const PROGRAM: &str = r#"use std.sqlite
fn show(rw:sqlite.Rw,id:Int)->Str!fs{
match rw.lookup("todo",id){
ok(some(row))=>"{row}"
ok(none)=>"none"
err(e)=>"error {e}"
}
}
fn main()!fs{
let rw=sqlite.open_rw("t.db").unwrap()
// alone: its own transaction
print("{rw.update_columns("todo",2,[("done",sqlite.Value.Int(1))]).unwrap()}")
print(show(rw,2))
// two columns, in a transaction of the caller's, then rolled back
let tx=rw.begin().unwrap()
print("{rw.update_columns("todo",1,[("title",sqlite.Value.Text("changed")),("done",sqlite.Value.Int(1))]).unwrap()}")
print(show(rw,1))
tx.rollback().unwrap()
print(show(rw,1))
// a row that is not there, an unknown column, NOT NULL, UNIQUE
print("{rw.update_columns("todo",99,[("done",sqlite.Value.Int(1))]).unwrap()}")
print("{rw.update_columns("todo",1,[("nope",sqlite.Value.Int(1))]).is_err()}")
print("{rw.update_columns("todo",1,[("title",sqlite.Value.Null)]).is_err()}")
print("{rw.update_columns("todo",1,[("tag",sqlite.Value.Text("tagb"))]).is_err()}")
print(show(rw,1))
// the key column that is not named is not touched; a long text moves the row to overflow pages
print("{rw.update_columns("todo",3,[("title",sqlite.Value.Text("x".repeat(9000))),("tag",sqlite.Value.Text("z"))]).unwrap()}")
}
"#;

#[test]
fn some_columns_change_and_sqlite_reads_the_file_back() {
    let Some(py) = python() else {
        eprintln!("skipped: no python with sqlite3");
        return;
    };
    let dir = common::scratch("sqlite-cols");
    let make = "import sqlite3\nc=sqlite3.connect('t.db')\nc.execute('create table todo(id integer primary key, title text not null, done integer, tag text unique)')\nc.execute('create index todo_done on todo(done)')\nfor i,t in [(1,'a'),(2,'b'),(3,'c')]:\n    c.execute('insert into todo values(?,?,0,?)',(i,'task '+t,'tag'+t))\nc.commit()\nc.close()\n";
    let o = Command::new(&py).args(["-I", "-c", make]).current_dir(&dir).output().unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    std::fs::write(dir.join("main.sq"), PROGRAM).unwrap();
    // Open files are native only (`siq run` has none, 9.541): the program is built.
    let exe = dir.join(if cfg!(windows) { "main.exe" } else { "main" });
    let b = common::siq_in(&dir, &["build", "main.sq", "-o", &exe.to_string_lossy()]);
    assert_eq!(b.status, 0, "{}{}", b.stdout, b.stderr);
    let ran = Command::new(&exe).current_dir(&dir).output().unwrap();
    let out = String::from_utf8_lossy(&ran.stdout).replace("\r\n", "\n");
    assert_eq!(ran.status.code(), Some(0), "{out}{}", String::from_utf8_lossy(&ran.stderr));
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines[0], "true", "{out}");
    assert!(lines[1].contains("Int(1)") && lines[1].contains("task b"), "{out}");
    assert_eq!(lines[2], "true", "{out}");
    assert!(lines[3].contains("changed"), "{out}");
    assert!(lines[4].contains("task a") && lines[4].contains("Int(0)"), "{out}");
    assert_eq!(lines[5], "false", "{out}");
    assert_eq!(&lines[6..9], ["true", "true", "true"], "{out}");
    assert!(lines[9].contains("task a"), "{out}");
    assert_eq!(lines[10], "true", "{out}");
    let check = "import sqlite3\nc=sqlite3.connect('t.db')\nprint(c.execute('pragma integrity_check').fetchall())\nprint(c.execute('select id,title,done,tag from todo order by id').fetchall())\nprint(c.execute('select id from todo where done=1 order by id').fetchall())\n";
    let o = Command::new(&py).args(["-I", "-c", check]).current_dir(&dir).output().unwrap();
    let text = String::from_utf8_lossy(&o.stdout).to_string();
    let _ = std::fs::remove_dir_all(&dir);
    let ls: Vec<&str> = text.lines().collect();
    assert_eq!(ls[0], "[('ok',)]", "{text}");
    assert!(ls[1].starts_with("[(1, 'task a', 0, 'taga'), (2, 'task b', 1, 'tagb'), (3, 'xxxx"), "{text}");
    assert!(ls[1].ends_with(", 0, 'z')]") || ls[1].ends_with("'z')]"), "{text}");
    assert_eq!(ls[2], "[(2,)]", "{text}");
}
