//! An `impl` of a sub-trait is no `impl` of its supertraits: `impl Named for P` with `trait Named: Show` needs `P` to
//! implement `Show` (by an `impl`, a derive or the language), E0428 at the `impl` otherwise.

mod common;

const P: &str = "struct P {\n    x: Int\n}\n\n";

fn named(sup: &str, extra: &str) -> String {
    format!("{P}trait Named: {sup} {{\n    fn name(self) -> Int\n}}\n\nimpl Named for P {{\n    fn name(self) -> Int {{\n        self.x\n    }}\n}}\n\n{extra}\nfn main() {{\n    print(P {{ x: 1 }}.name())\n}}\n")
}

#[test]
fn an_impl_without_the_supertrait_is_refused() {
    for sup in ["Show", "Eq", "Ord", "Hash", "Clone", "Default", "Json"] {
        let found = common::findings(&named(sup, ""));
        // `Json` is what a struct of the program has when its parts have it (no derive is asked).
        if sup == "Json" {
            assert!(found.is_empty(), "{sup}: {found:?}");
            continue;
        }
        assert_eq!(found.iter().map(|f| f.0.as_str()).collect::<Vec<_>>(), ["E0428"], "{sup}: {found:?}");
        assert!(found[0].1.contains(&format!("does not implement `{sup}`")), "{sup}: {found:?}");
    }
    // A trait of the program, and one above it.
    let base = "trait Base {\n    fn base(self) -> Int\n}\n\n";
    assert_eq!(common::codes(&format!("{base}{}", named("Base", ""))), ["E0428"]);
    let chain = format!("{base}trait Mid: Base {{\n}}\n\n{}", named("Mid", "impl Mid for P {\n}\n"));
    assert_eq!(common::codes(&chain), ["E0428"], "{chain}");
}

#[test]
fn a_built_in_target_and_a_generic_impl_are_held_to_it_too() {
    let tr = "trait Base {\n    fn base(self) -> Int\n}\n\ntrait Sub2: Base {\n}\n\n";
    assert_eq!(common::codes(&format!("{tr}impl Sub2 for Int {{\n}}\n\nfn main() {{}}\n")), ["E0428"]);
    let boxed = "struct Box[T] {\n    v: T\n}\n\ntrait Named: Show {\n}\n\nimpl[T] Named for Box[T] {\n}\n\n";
    assert_eq!(common::codes(&format!("{boxed}fn main() {{}}\n")), ["E0428"]);
    let ok = format!("{boxed}impl[T: Show] Show for Box[T] {{\n    fn show(self) -> Str {{\n        \"{{self.v}}\"\n    }}\n}}\n\nfn main() {{}}\n");
    // `impl[T] Named` asks for `Show` of every `Box[T]`; the `Show` there is only for a `T` with `Show`.
    assert_eq!(common::codes(&ok), ["E0428"]);
    let bounded = ok.replace("impl[T] Named", "impl[T: Show] Named");
    assert_eq!(common::codes(&bounded), Vec::<String>::new(), "{bounded}");
}

#[test]
fn a_derive_an_impl_or_the_language_satisfies_it() {
    assert_eq!(common::codes(&format!("@derive(Eq, Show)\n{}", named("Show + Eq", ""))), Vec::<String>::new());
    assert_eq!(common::codes(&format!("@derive(Ord)\n{}", named("Eq", ""))), Vec::<String>::new());
    let written = named("Show", "impl Show for P {\n    fn show(self) -> Str {\n        \"p\"\n    }\n}\n");
    assert_eq!(common::codes(&written), Vec::<String>::new());
    assert_eq!(common::codes("trait Named: Show {\n}\n\nimpl Named for Int {\n}\n\nfn main() {}\n"), Vec::<String>::new());
}
