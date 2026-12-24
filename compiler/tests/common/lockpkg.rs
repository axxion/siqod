//! Packages with a lock for the tests of `siq.lock` (9.113 ceilings, 9.114 frozen builds).

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

pub struct Out {
    pub status: i32,
    pub out: String,
    pub err: String,
}

pub fn run(dir: &Path, args: &[&str], ci: bool) -> Out {
    let mut c = Command::new(super::siq());
    c.current_dir(dir).args(args).env_remove("CI");
    if ci {
        c.env("CI", "1");
    }
    let o: Output = c.output().unwrap();
    Out { status: o.status.code().unwrap_or(-1), out: String::from_utf8_lossy(&o.stdout).replace("\r\n", "\n"), err: String::from_utf8_lossy(&o.stderr).replace("\r\n", "\n") }
}

pub fn siq(dir: &Path, args: &[&str]) -> Out {
    run(dir, args, false)
}

pub fn scratch(name: &str) -> PathBuf {
    let dir = super::tmp_base().join(format!("siqod-lockceil-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

pub fn package(dir: &Path, name: &str, deps: &str, lib: &str) {
    let d = dir.join(name);
    std::fs::create_dir_all(d.join("src")).unwrap();
    std::fs::write(d.join("siq.toml"), format!("[package]\nname = \"{name}\"\nversion = \"1.0.0\"\nedition = \"2027\"\n{deps}")).unwrap();
    std::fs::write(d.join("src/lib.sq"), lib).unwrap();
}

pub const HI: &str = "pub fn hi() !stdio {\n    print(\"hi\")\n}\n";
pub const HI_AND_NET: &str = "pub fn hi() !stdio {\n    print(\"hi\")\n}\n\npub fn fetch() -> Str !net {\n    \"x\"\n}\n";
pub const MAIN: &str = "use greet\n\npub fn main() !stdio {\n    greet.hi()\n}\n";

pub fn app_manifest(caps: &str) -> String {
    format!("[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2027\"\n\n[caps]\nallow = [\"io\"]\n\n[deps]\ngreet = {{ path = \"../greet\", caps = [{caps}] }}\n")
}

/// `app` depends on `greet` (granted `caps`, a list as written in the manifest, `\"stdio\"` for one).
pub fn setup(name: &str, caps: &str, lib: &str) -> (PathBuf, PathBuf) {
    let dir = scratch(name);
    package(&dir, "greet", "", lib);
    let app = dir.join("app");
    std::fs::create_dir_all(app.join("src")).unwrap();
    std::fs::write(app.join("siq.toml"), app_manifest(caps)).unwrap();
    std::fs::write(app.join("src/main.sq"), MAIN).unwrap();
    (dir, app)
}

pub fn lock(app: &Path) -> String {
    std::fs::read_to_string(app.join("siq.lock")).unwrap().replace("\r\n", "\n")
}

pub fn greet_lib(dir: &Path, text: &str) {
    std::fs::write(dir.join("greet/src/lib.sq"), text).unwrap();
}

pub fn done(dir: &Path) {
    let _ = std::fs::remove_dir_all(dir);
}
