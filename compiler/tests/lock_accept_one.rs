//! `siq lock --accept-cap DEP:CAP` accepts one capability that grew; what is not named stays refused.

mod common;

use std::path::Path;

fn write(root: &Path, rel: &str, text: &str) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

#[test]
fn one_capability_at_a_time() {
    let root = common::scratch("lock-accept-one");
    for name in ["one", "two"] {
        write(&root, &format!("{name}/siq.toml"), &format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2027\"\n"));
        write(&root, &format!("{name}/src/lib.sq"), "pub fn n() -> Int {\n    1\n}\n");
    }
    let manifest = |one: &str, two: &str| {
        format!("[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2027\"\n\n[caps]\nallow = [\"io\", \"fs\", \"net\"]\n\n[deps]\none = {{ path = \"../one\"{one} }}\ntwo = {{ path = \"../two\"{two} }}\n")
    };
    write(&root, "app/src/main.sq", "use one\nuse two\n\nfn main() !stdio {\n    print(one.n() + two.n())\n}\n");
    write(&root, "app/siq.toml", &manifest("", ""));
    let app = root.join("app");
    assert_eq!(common::siq_in(&app, &["lock"]).status, 0);
    write(&root, "app/siq.toml", &manifest(", caps = [\"fs:read\"]", ", caps = [\"net\"]"));
    let lock = || std::fs::read_to_string(app.join("siq.lock")).unwrap();
    let before = lock();

    // A name that waits for nothing changes nothing.
    let o = common::siq_in(&app, &["lock", "--accept-cap", "one:net"]);
    assert!(o.status == 2 && o.stderr.contains("--accept-cap one:net`: no such") && o.stderr.contains("`two:net`"), "{}", o.stderr);
    assert_eq!(lock(), before);

    let o = common::siq_in(&app, &["lock", "--accept-cap", "one:fs:read"]);
    assert!(o.status == 2 && o.stderr.contains("--accept-cap two:net") && !o.stderr.contains("--accept-cap one:"), "{}", o.stderr);
    assert!(lock().contains("caps one fs:read\n") && !lock().contains("caps two net"), "{}", lock());
    let o = common::siq_in(&app, &["check", "--locked"]);
    assert!(o.status == 2 && o.stderr.contains("`two`") && !o.stderr.contains("`one`"), "{}", o.stderr);

    let o = common::siq_in(&app, &["lock", "--accept-cap", "two:net"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let o = common::siq_in(&app, &["check", "--locked"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
}
