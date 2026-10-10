//! `siq fix`, `siq ctx`, `siq api`, `siq query`.

use siqod::source::SourceFile;
use siqod::tools::{self, Project};

fn project(src: &str) -> (SourceFile, Project) {
    let file = SourceFile::new("t.sq", src);
    let p = Project::load(&file).unwrap_or_else(|_| panic!("syntax errors"));
    (file, p)
}

const BROKEN: &str = "enum Shape {\n    Circle(Float)\n    Square(Float)\n}\nfn area(s: Shape) -> Float {\n    match s {\n        Shape.Circle(r) => r * r\n    }\n}\nfn twice(x: Int) -> Int {\n    let unused = 3\n    x * 2\n}\npub fn main() {\n    let _a = twcie(2)\n}\n";

#[test]
fn fix_applies_safe_patches_and_guesses_only_on_request() {
    let file = SourceFile::new("t.sq", BROKEN);
    let safe = tools::fix(&file, false);
    assert!(safe.text.contains("let _unused = 3"));
    assert!(safe.text.contains("twcie(2)"), "spelling guesses wait for --all");
    assert!(!safe.text.contains("todo()"), "placeholders wait for --all");
    assert_eq!(safe.applied, 1);
    let all = tools::fix(&file, true);
    assert!(all.text.contains("twice(2)"));
    assert!(all.text.contains("        Square(_) => todo()\n"), "{}", all.text);
    assert!(!siqod::diag::has_errors(&all.remaining));
    // Nothing is left to do.
    let again = tools::fix(&SourceFile::new("t.sq", all.text.clone()), true);
    assert_eq!((again.applied, again.text), (0, all.text));
}

#[test]
fn json_diagnostics_say_whether_a_fix_is_safe() {
    let file = SourceFile::new("t.sq", BROKEN);
    let mut diags = vec![];
    siqod::driver::check(&file, &mut diags);
    let json = siqod::diag::render_json(&diags, &file);
    assert!(json.contains("\"safe\":true") && json.contains("\"safe\":false"));
}

const LIB: &str = "/// A point.\n@derive(Eq)\npub struct P {\n    pub x: Int\n    y: Int\n}\nimpl P {\n    /// The origin.\n    pub fn origin() -> P {\n        P { x: 0, y: 0 }\n    }\n    fn secret(self) -> Int {\n        self.y\n    }\n    pub fn sum(self) -> Int {\n        self.x + self.secret()\n    }\n}\n/// Distance from the origin, squared.\npub fn dist(p: P, scale: Int) -> Int !panic\n    requires scale > 0\n{\n    p.sum() * scale\n}\nfn helper() -> Int {\n    dist(P.origin(), 1) + dist(P.origin(), 2)\n}\n";

#[test]
fn ctx_gives_signatures_docs_and_mentioned_types() {
    let (_, p) = project(LIB);
    let out = tools::ctx(&p, "dist").unwrap();
    assert!(out.starts_with("/// Distance from the origin, squared.\npub fn dist(p: P, scale: Int) -> Int !panic\n    requires scale > 0\n"), "{out}");
    assert!(out.contains("/// A point.\n@derive(Eq)\npub struct P {"));
    assert!(!out.contains("p.sum() * scale"), "no bodies");
    let ty = tools::ctx(&p, "P").unwrap();
    assert!(ty.contains("    /// The origin.\n    pub fn origin() -> P\n") && ty.contains("pub fn sum(self) -> Int"));
    assert!(!ty.contains("secret"), "private methods are not part of the type's interface");
    assert_eq!(tools::ctx(&p, "P.sum").unwrap(), "impl P {\n    pub fn sum(self) -> Int\n}\n");
    assert!(tools::ctx(&p, "List.push").unwrap().contains("pub fn push(mut self, item: T)"));
    assert_eq!(tools::ctx(&p, "dsit").unwrap_err(), "no item named `dsit`; did you mean `dist`?");
}

#[test]
fn api_lists_public_items_without_bodies() {
    let (_, p) = project(LIB);
    let out = tools::api(&p, None);
    assert!(out.contains("pub fn dist(") && out.contains("pub fn origin() -> P"));
    assert!(!out.contains("helper") && !out.contains("secret") && !out.contains("self.y"));
    let (_, p) = project("use std.fs\n");
    let fs = tools::api(&p, Some("fs"));
    assert!(fs.contains("pub fn read_text(path: Str) -> Res[Str, fs.Err] !fs\n"));
    assert!(!fs.contains("sys_read") && !fs.contains("@intrinsic") && !fs.contains("status == 0"));
    // Library structs hide private fields.
    let (_, p) = project("pub fn main() {\n}\n");
    assert!(tools::api(&p, Some("core")).contains("pub struct Map[K, V]\n"));
}

#[test]
fn queries_find_types_and_callers() {
    let (file, p) = project(LIB);
    let at = |line, col| tools::type_at(&p, tools::offset(&file, line, col).unwrap()).map(|(t, s)| (t, file.slice(s).to_string()));
    assert_eq!(at(23, 5), Some(("P".into(), "p".into())));
    assert_eq!(at(23, 15), Some(("Int".into(), "scale".into())));
    assert_eq!(at(26, 23), Some(("Int".into(), "dist(P.origin(), 1)".into())));
    assert_eq!(at(1, 1), None);
    let calls: Vec<(u32, u32)> = tools::callers(&p, "dist").iter().map(|s| file.line_col(s.lo)).collect();
    assert_eq!(calls, vec![(26, 5), (26, 27)]);
    let sums: Vec<(u32, u32)> = tools::callers(&p, "P.sum").iter().map(|s| file.line_col(s.lo)).collect();
    assert_eq!(sums, vec![(23, 7)]);
}
