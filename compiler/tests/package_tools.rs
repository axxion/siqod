//! Package tooling that answered wrongly without saying so (DK11, DK12): `fix` on the files of a package.

mod common;

use std::path::{Path, PathBuf};

const TOML: &str = "[package]\nname = \"shop\"\nversion = \"0.1.0\"\nedition = \"2027\"\n";

fn package(tag: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = common::scratch(tag);
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(dir.join("siq.toml"), TOML).unwrap();
    for (name, text) in files {
        std::fs::write(dir.join(name), text).unwrap();
    }
    dir
}

fn read(dir: &Path, name: &str) -> String {
    std::fs::read_to_string(dir.join(name)).unwrap().replace("\r\n", "\n")
}

/// A trait of one module implemented for a struct of another whose field has a name close to the method's: a file alone
/// does not know the method and takes it for the field.
const RATES: &str = "pub trait Source {\n    fn rate(self, code: Str) -> Opt[Int]\n}\n\npub fn twice(n: Int) -> Int {\n    n * 2\n}\n";
const MAIN: &str = "use pkg.rates\n\nstruct Table {\n    rates: List[Int]\n}\n\nimpl rates.Source for Table {\n    fn rate(self, code: Str) -> Opt[Int] {\n        if code == \"USD\" {\n            return some(self.rates[0])\n        }\n        none\n    }\n}\n\nfn main() {\n    let table = Table{rates: [21]}\n    print(rates.twice(table.rate(\"USD\").unwrap_or(0)))\n}\n";

#[test]
fn fix_leaves_a_correct_package_as_it_is() {
    let dir = package("fix-correct", &[("src/main.sq", MAIN), ("src/rates.sq", RATES)]);
    for cmd in [&["fix", "--all", "src/main.sq"][..], &["fix", "--all"], &["fix", "src/main.sq"], &["fix", "--all"]] {
        let o = common::siq_in(&dir, cmd);
        assert_eq!(o.status, 0, "{cmd:?}: {}", o.stderr);
        assert!(o.stderr.contains("src/main.sq: 0 fixes applied, 0 errors left"), "{cmd:?}: {}", o.stderr);
        assert_eq!(read(&dir, "src/main.sq"), MAIN, "{cmd:?}");
        assert_eq!(read(&dir, "src/rates.sq"), RATES, "{cmd:?}");
    }
    // A dry run prints each file once.
    let o = common::siq_in(&dir, &["fix", "--all", "--dry-run"]);
    assert_eq!(o.stdout.matches("impl rates.Source for Table").count(), 1, "{}", o.stdout);
}

#[test]
fn fix_of_a_package_with_an_error_elsewhere_leaves_the_correct_file() {
    let wrong = "pub fn bad() -> Int {\n    \"x\"\n}\n";
    for other in [wrong, "pub fn bad( -> Int {\n    1\n}\n"] {
        let dir = package("fix-elsewhere", &[("src/main.sq", MAIN), ("src/rates.sq", RATES), ("src/other.sq", other)]);
        let o = common::siq_in(&dir, &["fix", "--all", "src/main.sq"]);
        assert_eq!(o.status, 1, "{}", o.stderr);
        assert!(o.stderr.contains("left (in src/other.sq"), "{}", o.stderr);
        assert_eq!(read(&dir, "src/main.sq"), MAIN);
    }
}

#[test]
fn fix_still_repairs_a_real_typo_across_modules() {
    let typo = MAIN.replace("rates.twice(", "rates.twise(");
    let dir = package("fix-typo", &[("src/main.sq", &typo), ("src/rates.sq", RATES)]);
    let o = common::siq_in(&dir, &["fix", "--all", "src/main.sq"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    assert!(o.stderr.contains("src/main.sq: 1 fix applied, 0 errors left"), "{}", o.stderr);
    assert!(read(&dir, "src/main.sq").contains("rates.twice("), "{}", read(&dir, "src/main.sq"));
    // And it has nothing left to do the next time.
    let o = common::siq_in(&dir, &["fix", "--all"]);
    assert!(o.stderr.contains("src/main.sq: 0 fixes applied") && !o.stderr.contains("1 fix "), "{}", o.stderr);
}

/// An effect that a module's function has through another module is not "never performed": a file alone took it away and the
/// package put it back, on every run.
#[test]
fn fix_says_nothing_was_applied_once_the_package_is_fixed() {
    let disk = "pub fn has(path: Str) -> Bool !fs {\n    fs.exists(path)\n}\n";
    let main = "use pkg.disk\n\nfn main() !fs {\n    print(disk.has(\"nothing\"))\n}\n";
    let user = "use pkg.disk\n\npub fn both(a: Str) -> Bool !fs {\n    disk.has(a)\n}\n";
    let dir = package("fix-twice", &[("src/main.sq", main), ("src/disk.sq", disk), ("src/user.sq", user)]);
    for _ in 0..2 {
        let o = common::siq_in(&dir, &["fix", "--all"]);
        assert_eq!(o.status, 0, "{}", o.stderr);
        assert!(o.stderr.matches("0 fixes applied, 0 errors left").count() == 3, "{}", o.stderr);
    }
    assert_eq!(read(&dir, "src/user.sq"), user);
}

#[test]
fn fix_checks_a_lib_beside_main_as_a_program_of_its_own() {
    let lib = "pub fn five() -> Int {\n    let n = 5\n    m + n\n}\n";
    let dir = package("fix-lib", &[("src/main.sq", "fn main() {\n    print(1)\n}\n"), ("src/lib.sq", lib)]);
    let o = common::siq_in(&dir, &["fix"]);
    assert_eq!(o.status, 1, "{}", o.stderr);
    assert!(o.stderr.contains("src/lib.sq: 0 fixes applied, 1 error left"), "{}", o.stderr);
}
