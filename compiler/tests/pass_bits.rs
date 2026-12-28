//! The flags of `passes` (`selfhost/src/opt.sq`, `selfhost/src/codegen.sq`) are bits of one Int: two constants on the same bit would turn
//! each other on, so the test lists every `pub const NAME=1<<N` and every power of two written out, and fails on a bit used twice.

use std::collections::BTreeMap;
use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..")
}

/// `(name, bit)` of each constant of `file` whose value is a power of two (`1<<N` or the number itself); sums such as `ALL` are no flags.
fn flags(file: &str) -> Vec<(String, u32)> {
    let text = std::fs::read_to_string(root().join(file)).unwrap_or_else(|e| panic!("{file}: {e}"));
    let mut out = vec![];
    for line in text.lines() {
        let Some(rest) = line.strip_prefix("pub const ") else { continue };
        let Some((name, value)) = rest.split_once('=') else { continue };
        let value = value.trim();
        let bit = if let Some(n) = value.strip_prefix("1<<") {
            n.trim().parse::<u32>().ok()
        } else {
            value.parse::<u64>().ok().filter(|v| v.is_power_of_two()).map(|v| v.trailing_zeros())
        };
        if let Some(b) = bit {
            out.push((name.trim().to_string(), b));
        }
    }
    out
}

#[test]
fn no_two_flags_of_the_passes_share_a_bit() {
    let mut seen: BTreeMap<u32, String> = BTreeMap::new();
    let mut count = 0;
    for file in ["selfhost/src/opt.sq", "selfhost/src/codegen.sq"] {
        for (name, bit) in flags(file) {
            // `codegen.sq` also holds constants that are no flags (`TARGET_*`, sizes): only the ones the passes carry count.
            if file.ends_with("codegen.sq") && !["REGCHECK", "TIMEPASSES", "CONTAIN", "NOFLAT", "LIB"].contains(&name.as_str()) {
                continue;
            }
            assert!(bit < 63, "{file}: {name} is on bit {bit}, which is the sign of the Int");
            if let Some(other) = seen.insert(bit, format!("{file}:{name}")) {
                panic!("bit {bit} is used by {other} and by {file}:{name}");
            }
            count += 1;
        }
    }
    assert!(count >= 40, "only {count} flags were found: the test no longer reads the constants");
}

/// A module that `opt.sq` uses cannot use `opt`, so `vecloop.sq` keeps its own copies of the bits it tests: they must be the bits of the same name in `opt.sq`.
#[test]
fn the_copies_of_the_bits_in_vecloop_are_those_of_opt() {
    let opt: BTreeMap<String, u32> = flags("selfhost/src/opt.sq").into_iter().collect();
    let text = std::fs::read_to_string(root().join("selfhost/src/vecloop.sq")).unwrap();
    let mut seen = 0;
    for line in text.lines() {
        let Some(rest) = line.strip_prefix("const ") else { continue };
        let Some((name, value)) = rest.split_once("=1<<") else { continue };
        let bit: u32 = value.trim().parse().unwrap();
        assert_eq!(opt.get(name), Some(&bit), "vecloop.sq: {name} is on bit {bit}, opt.sq has {:?}", opt.get(name));
        seen += 1;
    }
    assert!(seen >= 5, "only {seen} copies were found");
}

/// `--no-opt` and `--opt=` replace `passes` while the arguments are read, so a flag of `siq build` that is a bit of it must not be set there: `--contain-traps --no-opt` lost the first.
/// The flags go to `marks` (or a `Bool`), which is added after the last argument.
#[test]
fn no_flag_of_a_build_is_set_in_the_passes_while_the_arguments_are_read() {
    let text = std::fs::read_to_string(root().join("selfhost/src/build.sq")).unwrap();
    let from = text.find("\nvar marks=0\n").expect("`marks` in `cli`");
    let to = from + text[from..].find("\npasses=passes|marks\n").expect("the marks are added to the passes");
    let args = &text[from..to];
    assert!(args.contains("\npasses=0\n") && args.matches("\nmarks=marks|").count() >= 7, "the reading of the arguments has moved");
    assert!(!args.contains("passes=passes|"), "a flag is a bit of `passes` before the last argument: `--no-opt` after it takes it out");
}
