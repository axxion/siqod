//! A `priv` field of an enum variant is private to its module, as one of a struct is: another package cannot write the
//! variant, read the field through a pattern, or make one through `Json`.

mod common;

use std::path::PathBuf;
use std::process::{Command, Output};


struct Case {
    dir: PathBuf,
}

impl Case {
    /// A program `app` with the dependency `dep`, which is granted nothing.
    fn new(name: &str, dep: &str, app: &str) -> Case {
        let dir = common::tmp_base().join(format!("siqod-forge-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for (pkg, file, deps, source) in [("app", "main.sq", "dep = { path = \"../dep\" }\n", app), ("dep", "lib.sq", "", dep)] {
            let at = dir.join(pkg);
            std::fs::create_dir_all(at.join("src")).unwrap();
            std::fs::write(at.join("siq.toml"), format!("[package]\nname = \"{pkg}\"\nversion = \"0.1.0\"\nedition = \"2027\"\n\n[deps]\n{deps}")).unwrap();
            std::fs::write(at.join("src").join(file), source).unwrap();
        }
        Case { dir }
    }

    fn siq(&self, args: &[&str]) -> Output {
        Command::new(common::siq()).current_dir(self.dir.join("app")).args(args).output().unwrap()
    }
}

impl Drop for Case {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn all_text(o: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr)).replace("\r\n", "\n")
}

const DEP: &str = "pub enum E {\n    V { priv x: Int, y: Int }\n    W\n}\n\npub fn make() -> E {\n    E.V { x: 1, y: 2 }\n}\n\npub fn get(e: E) -> Int {\n    match e {\n        E.V { x, y } => x + y\n        E.W => 0\n    }\n}\n";

fn refused(name: &str, app: &str, code: &str) {
    let c = Case::new(name, DEP, app);
    let o = c.siq(&["check"]);
    let t = all_text(&o);
    assert!(!o.status.success(), "{name} was accepted:\n{t}");
    assert!(t.contains(code), "{name}: expected {code}:\n{t}");
}

#[test]
fn another_package_cannot_write_or_read_the_field() {
    refused("variant-literal", "use dep\n\nfn main() {\n    print(dep.get(dep.E.V { x: 41, y: 1 }))\n}\n", "E0216");
    refused("variant-pattern", "use dep\n\nfn main() {\n    match dep.make() {\n        dep.E.V { x, .. } => print(x)\n        dep.E.W => {}\n    }\n}\n", "E0216");
    refused("variant-json", "use dep\n\nfn main() {\n    let e = json.decode[dep.E](\"0\")\n    print(e.is_ok())\n}\n", "E0428");
    refused("variant-zeroed", "use dep\n\nfn main() {\n    let a: Array[dep.E, 2] = Array.zeroed()\n    print(a.len())\n}\n", "E0428");
}

#[test]
fn the_public_fields_and_the_package_s_functions_still_work() {
    let app = "use dep\n\nfn main() {\n    let e = dep.make()\n    match e {\n        dep.E.V { y, .. } => print(y)\n        dep.E.W => {}\n    }\n    print(dep.get(e))\n}\n";
    let c = Case::new("variant-ok", DEP, app);
    let o = c.siq(&["run"]);
    assert!(o.status.success(), "{}", all_text(&o));
    assert_eq!(String::from_utf8_lossy(&o.stdout).replace("\r\n", "\n"), "2\n3\n");
}
