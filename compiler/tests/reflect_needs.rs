//! A generic function that goes over the fields of `T` (`comptime for f in type_info[T].fields`) uses the traits of `T` on each field: `T: Field` does not say
//! that the fields have `Field`. `siq check` said ok for a struct with a field that does not, and `run` and `build` stopped at "`Field.cell` is not available".
//! It is E0428 at the call that gives the type, or at the `impl` whose default body has the loop (`diag/e0428_reflect_field.sq` records the text).

mod common;

const TRAIT: &str = "trait Field{\nfn cell(self)->Str\n}\nimpl Field for Int{\nfn cell(self)->Str{\n\"{self}\"\n}\n}\nfn row[T:Field](x:T)->Str{\nvar out=\"\"\ncomptime for f in type_info[T].fields{\nout+=f.get(x).cell()\n}\nout\n}\n";

fn errors(rest: &str) -> Vec<(String, String)> {
    common::findings(&format!("{TRAIT}{rest}")).into_iter().filter(|(c, _)| c.starts_with('E')).collect()
}

#[test]
fn a_field_without_the_trait_is_an_error_wherever_the_type_comes_from() {
    let part = "struct Part{\nid:Int\nw:Float\n}\nimpl Field for Part{\nfn cell(self)->Str{\n\"p\"\n}\n}\n";
    let want = "`Float` does not implement `Field`, which `row` needs of the field `w` of `Part`";
    for (what, code) in [
        ("a call", "fn main(){\nprint(row(Part{id:1,w:2.0}))\n}\n"),
        ("a test", "test\"t\"{\nassert row(Part{id:1,w:2.0})!=\"\"\n}\n"),
        ("a function nothing calls", "pub fn text(p:Part)->Str{\nrow(p)\n}\n"),
        ("the function as a value", "fn main(){\nprint([Part{id:1,w:2.0}].map(row).len())\n}\n"),
        ("a closure", "fn main(){\nprint([Part{id:1,w:2.0}].map(|p|row(p)).len())\n}\n"),
        ("a generic function between", "fn twice[A:Field](a:A)->Str{\nrow(a)+row(a)\n}\nfn main(){\nprint(twice(Part{id:1,w:2.0}))\n}\n"),
    ] {
        let found = errors(&format!("{part}{code}"));
        assert_eq!(found, [("E0428".to_string(), want.to_string())], "{what}");
    }
}

/// The bound of a function the field is given to, a list of the field's type, an operator, a `dyn`, a field of a field.
#[test]
fn every_use_of_the_field_counts() {
    let part = "struct Part{\nid:Int\nw:Bool\n}\nimpl Field for Part{\nfn cell(self)->Str{\ngo(self)\n}\n}\nfn main(){\nprint(Part{id:1,w:true}.cell())\n}\n";
    for (what, body) in [
        ("a bound", "fn one[A:Field](a:A)->Str{\na.cell()\n}\nfn go[T:Field](x:T)->Str{\nvar out=\"\"\ncomptime for f in type_info[T].fields{\nout+=one(f.get(x))\n}\nout\n}\n"),
        ("a dyn", "fn go[T:Field+Send](x:T)->Str{\nvar out=\"\"\ncomptime for f in type_info[T].fields{\nlet d=f.get(x).to[dyn Field]()\nout+=d.cell()\n}\nout\n}\n"),
    ] {
        let found = errors(&format!("{body}{part}"));
        assert!(found.iter().any(|(c, m)| c == "E0428" && m.starts_with("`Bool` does not implement `Field`") && m.ends_with("the field `w` of `Part`")), "{what}: {found:?}");
    }
    let deep = "struct In{\nb:Bool\n}\nstruct Out{\ni:In\n}\nimpl Field for In{\nfn cell(self)->Str{\n\"i\"\n}\n}\nimpl Field for Out{\nfn cell(self)->Str{\n\"o\"\n}\n}\nfn two[T:Field](x:T)->Str{\nvar out=\"\"\ncomptime for f in type_info[T].fields{\nout+=row(f.get(x))\n}\nout\n}\nfn main(){\nprint(two(Out{i:In{b:true}}))\n}\n";
    assert_eq!(errors(deep), [("E0428".to_string(), "`Bool` does not implement `Field`, which `row` needs of the field `b` of `In`".to_string())]);
}

/// What has the trait in every field passes and runs; the loop asks for what it uses only.
#[test]
fn a_type_whose_fields_have_it_runs() {
    let src = format!(
        "{TRAIT}trait Names{{\nfn names(self)->Str{{\nvar out=\"\"\ncomptime for f in type_info[Self].fields{{\nout+=f.name\n}}\nout\n}}\n}}\nstruct In{{\na:Int\n}}\nstruct Out{{\ni:In\nn:Int\n}}\nstruct Odd{{\nx:Float\nl:List[Str]\n}}\nimpl Field for In{{\nfn cell(self)->Str{{\n\"[{{row(self)}}]\"\n}}\n}}\nimpl Field for Out{{\nfn cell(self)->Str{{\nrow(self)\n}}\n}}\nimpl Names for Odd{{\n}}\nfn main(){{\nprint(Out{{i:In{{a:4}},n:5}}.cell())\nprint(Odd{{x:1.0,l:[]}}.names())\n}}\n"
    );
    assert_eq!(common::codes(&src), Vec::<String>::new());
    assert_eq!(common::interp(&src).unwrap(), "[4]5\nxl\n");
}

/// A `default` that a build makes itself (zeros, empty, `none`, a struct of such parts) needs no `impl`; a function or an enum has none.
#[test]
fn a_default_of_a_field_is_there_when_a_build_can_make_it() {
    let src = |field: &str, more: &str| {
        format!("{more}struct In{{\nn:Int\n}}\nstruct V{{\na:Int\nm:Map[Str,Int]\ni:In\nx:{field}\n}}\nimpl Default for V{{\nfn default()->V{{\nfill()\n}}\n}}\nfn fill[T:Default]()->T{{\ncomptime for _f in type_info[T].fields{{\none()\n}}\n}}\nfn one[F:Default]()->F{{\nF.default()\n}}\nfn main(){{\nlet v=V.default()\nprint(\"{{v.a}} {{v.m.len()}} {{v.i.n}}\")\n}}\n")
    };
    let kind = "enum Kind{\nA\nB\n}\n";
    let chosen = "enum Kind{\nA\nB\n}\nimpl Default for Kind{\nfn default()->Kind{\nKind.B\n}\n}\n";
    for (field, more) in [("Opt[Int]", ""), ("(Str,Array[Bool,2])", ""), ("Kind", chosen)] {
        let ok = src(field, more);
        assert_eq!(common::codes(&ok), Vec::<String>::new(), "{field}");
        assert_eq!(common::interp(&ok).unwrap(), "0 0 0\n", "{field}");
    }
    for (field, more) in [("||->Int", ""), ("Kind", kind), ("Ptr[U8]", "")] {
        assert_eq!(common::codes(&src(field, more)), ["E0428"], "{field}");
    }
}
