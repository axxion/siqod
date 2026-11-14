//! Diagnostics. Every diagnostic has a stable code, a precise span and,
//! whenever possible, at least one machine-applicable fix.

use crate::json;
use crate::source::{SourceFile, Span};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Severity {
    Error,
    Warning,
}

#[derive(Clone, Debug)]
pub struct Fix {
    pub span: Span,
    pub with: String,
}

#[derive(Clone, Debug)]
/// A diagnostic. All `fixes` of one diagnostic form a single patch and are applied together.
pub struct Diag {
    pub code: &'static str,
    pub severity: Severity,
    pub msg: String,
    pub span: Span,
    pub fixes: Vec<Fix>,
    pub notes: Vec<String>,
    /// The fix is a likely guess (a spelling suggestion); `siq fix` applies it only with `--all`.
    pub guess: bool,
}

impl Diag {
    pub fn error(code: &'static str, span: Span, msg: impl Into<String>) -> Diag {
        Diag { code, severity: Severity::Error, msg: msg.into(), span, fixes: vec![], notes: vec![], guess: false }
    }

    pub fn warning(code: &'static str, span: Span, msg: impl Into<String>) -> Diag {
        Diag { severity: Severity::Warning, ..Diag::error(code, span, msg) }
    }

    pub fn fix(mut self, span: Span, with: impl Into<String>) -> Diag {
        self.fixes.push(Fix { span, with: with.into() });
        self
    }

    /// A fix that is a likely guess, such as the closest known name.
    pub fn guess(mut self, span: Span, with: impl Into<String>) -> Diag {
        self.guess = true;
        self.fix(span, with)
    }

    /// Whether `siq fix` applies the patch without `--all`: not a guess, and
    /// no `todo()` placeholder that would turn a compile error into a panic.
    pub fn safe_fix(&self) -> bool {
        !self.fixes.is_empty() && !self.guess && !self.fixes.iter().any(|f| f.with.contains("todo()"))
    }

    pub fn note(mut self, note: impl Into<String>) -> Diag {
        self.notes.push(note.into());
        self
    }
}

/// Lexer/parser errors (E00xx, E01xx). Semantic passes are skipped when present
/// so that one typo does not cascade into unrelated follow-up errors.
pub fn has_syntax_errors(diags: &[Diag]) -> bool {
    diags.iter().any(|d| d.severity == Severity::Error && (d.code.starts_with("E00") || d.code.starts_with("E01")))
}

pub fn has_errors(diags: &[Diag]) -> bool {
    diags.iter().any(|d| d.severity == Severity::Error)
}

pub fn render_human(diags: &[Diag], file: &SourceFile) -> String {
    let mut out = String::new();
    for d in diags {
        let (name, line, col) = file.locate(d.span.lo);
        let sev = match d.severity {
            Severity::Error => "error",
            Severity::Warning => "warning",
        };
        out.push_str(&format!("{sev}[{}]: {}\n  --> {name}:{line}:{col}\n", d.code, d.msg));
        let text = file.line_text_at(d.span.lo);
        let width = file.slice(d.span).chars().take_while(|&c| c != '\n').count().max(1);
        out.push_str(&format!("   | {text}\n   | {}{}\n", " ".repeat(col as usize - 1), "^".repeat(width)));
        for f in &d.fixes {
            let (fl, fc) = { let (_, l, c) = file.locate(f.span.lo); (l, c) };
            if f.span.is_empty() {
                out.push_str(&format!("   = fix: insert `{}` at {fl}:{fc}\n", f.with));
            } else {
                out.push_str(&format!("   = fix: replace `{}` at {fl}:{fc} with `{}`\n", file.slice(f.span), f.with));
            }
        }
        for n in &d.notes {
            out.push_str(&format!("   = note: {n}\n"));
        }
    }
    out
}

/// One line per finding: `file:line:col code message`, then ` | fix ` with each edit of
/// the patch (`+text` inserts, `old=>new` replaces; `@line:col` when it is elsewhere,
/// `?` before a guess). Notes are left out.
pub fn render_brief(diags: &[Diag], file: &SourceFile) -> String {
    let mut out = String::new();
    for d in diags {
        let (name, line, col) = file.locate(d.span.lo);
        let warn = if d.severity == Severity::Warning { " (warning)" } else { "" };
        out.push_str(&format!("{name}:{line}:{col} {}{warn} {}", d.code, d.msg.replace('\n', " ")));
        if !d.fixes.is_empty() {
            out.push_str(if d.guess { " | fix? " } else { " | fix " });
            let edits: Vec<String> = d
                .fixes
                .iter()
                .map(|f| {
                    let (_, fl, fc) = file.locate(f.span.lo);
                    let at = if (fl, fc) == (line, col) { String::new() } else { format!("@{fl}:{fc} ") };
                    if f.span.is_empty() { format!("{at}+{}", f.with) } else { format!("{at}{}=>{}", file.slice(f.span), f.with) }
                })
                .collect();
            out.push_str(&edits.join(" ; "));
        }
        out.push('\n');
    }
    out
}

pub fn render_json(diags: &[Diag], file: &SourceFile) -> String {
    let errors = diags.iter().filter(|d| d.severity == Severity::Error).count();
    let mut out = format!("{{\"file\":{},\"errors\":{errors},\"warnings\":{},\"diagnostics\":[", json::str(&file.name), diags.len() - errors);
    for (i, d) in diags.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        let (name, line, col) = file.locate(d.span.lo);
        let (_, eline, ecol) = file.locate(d.span.hi.max(d.span.lo));
        let sev = if d.severity == Severity::Error { "error" } else { "warning" };
        out.push_str(&format!(
            "{{\"code\":\"{}\",\"severity\":\"{sev}\",\"msg\":{},\"at\":{{\"file\":{},\"line\":{line},\"col\":{col},\"end_line\":{eline},\"end_col\":{ecol},\"offset\":{},\"len\":{}}},\"fix\":[",
            d.code,
            json::str(&d.msg),
            json::str(name),
            d.span.lo,
            d.span.len()
        ));
        for (j, f) in d.fixes.iter().enumerate() {
            if j > 0 {
                out.push(',');
            }
            let (fl, fc) = { let (_, l, c) = file.locate(f.span.lo); (l, c) };
            out.push_str(&format!(
                "{{\"line\":{fl},\"col\":{fc},\"offset\":{},\"len\":{},\"with\":{}}}",
                f.span.lo,
                f.span.len(),
                json::str(&f.with)
            ));
        }
        out.push_str(&format!("],\"safe\":{},\"notes\":[", d.safe_fix()));
        for (j, n) in d.notes.iter().enumerate() {
            if j > 0 {
                out.push(',');
            }
            out.push_str(&json::str(n));
        }
        out.push_str(&format!("],\"explain\":\"siq explain {}\"}}", d.code));
    }
    out.push_str("]}");
    out
}

/// Stable diagnostic codes with a one-paragraph explanation (`siq explain`).
pub const CODES: &[(&str, &str)] = &[
    ("E0001", "Unexpected character. Siqod source is ASCII outside of string and char literals and comments."),
    ("E0002", "Unterminated string or char literal. Close it with `\"` (or `'`) on the same line; use `\\n` for line breaks."),
    ("E0003", "Invalid escape sequence. Valid escapes: \\n \\r \\t \\0 \\\\ \\\" \\' \\{ \\} \\u{HEX}."),
    ("E0004", "Invalid number literal (bad digit for the base, missing digits, or value too large)."),
    ("E0005", "Unbalanced bracket. Every `(`, `[` and `{` must be closed by the matching `)`, `]`, `}`."),
    ("E0006", "Empty, unterminated or count-shaped (`{2,5}`) `{...}` interpolation inside a string literal. Use `\\{` for a literal brace, as in the counts of a regular expression: `\"a\\{2,5}\"`."),
    ("E0007", "Invalid char literal. A char literal holds exactly one Unicode scalar value, e.g. 'a'."),
    ("E0100", "Unexpected token: the parser expected something else here. See the message for what was expected."),
    ("E0101", "Expected an item. Top level accepts: use, fn, struct, enum, trait, impl, const, type, test, prop, extern, and statements (let, var, for, while, loop, if, match, calls), which form `main`."),
    ("E0102", "A file with statements at the top level has them as the body of `main`; it cannot also define `fn main`."),
    ("E0102", "Expected end of line. Siqod has one statement per line and no semicolons."),
    ("E0103", "Semicolons are not used in Siqod. Remove it; a newline ends a statement."),
    ("E0104", "Comparison operators cannot be chained (`a < b < c`). Write `a < b and b < c`."),
    ("E0105", "Function body required. Only trait and extern declarations may omit the body."),
    ("E0106", "Use `and`, `or`, `not` instead of `&&`, `||`, `!`. `!` is reserved for effects (`!io`)."),
    ("E0107", "A test or prop name must be a plain string literal without interpolation."),
    ("E0108", "Expected a type."),
    ("E0109", "Expected a pattern."),
    ("E0110", "Generic parameters use square brackets: `List[Int]`, `fn f[T](x: T)`. Angle brackets are comparison operators."),
    ("E0111", "Function types are written `|A, B| -> R`; closures are written `|a, b| expr`."),
    ("E0200", "Unknown name. The name is not a local, a module item, an import or a built-in. Check the spelling or add a `use`."),
    ("E0201", "Duplicate definition. Each name is defined once per module (items, imports), per type (fields, variants) and per generic list."),
    ("E0202", "Unknown type. Types are PascalCase: built-ins (Int, Str, List, Opt, Res, ...), module types, generic parameters, or `module.Type`."),
    ("E0203", "Unknown effect. Known effects: fs net env proc time rand io alloc async panic unsafe ffi, or a lowercase effect parameter (`fn f[e](...)`)."),
    ("E0204", "`self` / `Self` used outside of a method / impl, or `self` not the first parameter."),
    ("E0205", "Shadowing is not allowed. A name has exactly one meaning inside a function; choose a distinct name."),
    ("E0206", "`break` or `continue` outside of a loop (closures are a loop boundary)."),
    ("E0207", "Unknown attribute. Known: @derive @layout @packed @align @inline @cold @no_mangle @section @interrupt @export @test_only."),
    ("E0208", "Every alternative of an or-pattern `a | b` must bind exactly the same names."),
    ("E0209", "The imported module has no item of that name."),
    ("E0211", "An item is private to its module. Mark it `pub` to use it from another module."),
    ("E0216", "A field is private to the module of its struct unless marked `pub`. Other modules cannot read or set it, nor build the struct with a literal while it has a private field: use the functions of its module."),
    ("E0217", "A module of the standard library (`compiler/std/*.sq`, or the library directory the Siqod compiler is given with `--std`) does not parse or check. The message names the module, line and column, and the original finding. The library ships with the compiler, so this is a bug in it, not in the program; nothing is built on a library that does not check."),
    ("E0218", "The program uses something its target cannot provide. `--target wasm` writes a WebAssembly module for WASI preview 1 runtimes (wasmtime, wasmer, node): it has standard output and error, the arguments, the environment, clocks and sleeping, and `std.task`, but no sockets (`std.net`, so no `std.http` or `std.tls` either), no files (`std.fs`), no C functions (`extern \"c\"`), no raw memory (`Ptr`), no SIMD vectors and no `asm`. `--target linux-arm64` writes static executables that make their system calls themselves: there is no C library to call, so C functions (`extern \"c\"`) are refused there. Build for a target that has what the program uses, or keep the program to what the target has."),
    ("E0212", "A `use pkg.x.y` names no module of the package: the file `src/x/y.sq` does not exist."),
    ("E0442", "`comptime` code runs before the program and cannot use the locals of the function around it."),
    ("E0443", "`comptime` code must be pure: no effects other than `panic`, so builds stay reproducible."),
    ("E0444", "A `comptime` value must be a number, boolean, character or text to be put into the program; a failure while computing it is reported here too."),
    ("E0445", "`comptime for` goes over `type_info[T].fields`, `type_info[T].variants`, or the `fields` of a variant inside such a loop; the loop is unrolled when the program is compiled."),
    ("E0213", "Modules import each other in a cycle. Move the shared items into a module both can import."),
    ("E0214", "A dependency performs an effect it was not granted. Grant it in `[deps]` with `caps = [..]`, or choose another dependency."),
    ("E0215", "A trailing `...` (a variadic parameter list) is only allowed on foreign functions declared in `extern \"c\" { }`, such as `fn printf(fmt: Ptr[U8], ...) -> I32`."),
    ("E0210", "Naming convention violated. Types, traits, variants, type parameters: PascalCase. Functions, variables, fields, modules: snake_case. Constants: SCREAMING_CASE."),
    ("E0300", "Wrong number of generic arguments for a type (e.g. `List[Int, Int]`, or `Opt` without `[T]`)."),
    ("E0301", "A trait was used as a type. Use a generic parameter `[T: Trait]` (static dispatch) or `dyn Trait` (dynamic dispatch)."),
    ("E0302", "A struct contains itself by value and would have infinite size. Put the recursive field behind `Opt[...]`, `List[...]`, `Ref[...]`, or use an enum (recursive enums are boxed automatically)."),
    ("E0303", "Const generic argument problem: `Array[T, N]` and `Vec[T, N]` take an integer literal as their second argument."),
    ("E0304", "Trait bound problem: bounds (`[T: A + B]`, supertraits, `dyn X`) must name traits; effect parameters take no bounds."),
    ("E0305", "Unsupported extern ABI. Only `extern \"c\" { ... }` is supported."),
    ("E0307", "A `@layout(c)` struct must have a C representation: no generic parameters, and fields that are numbers, `Bool`, `Char` or `Ptr`."),
    ("E0306", "A type alias refers to itself. Aliases are pure renames; use a struct or enum for recursive types."),
    ("E0400", "Mismatched types. Siqod never converts implicitly: numbers keep their exact type (`x.to[F64]()` converts), `Opt`/`Res` values are built with some/none/ok/err."),
    ("E0401", "Operator applied to the wrong type: arithmetic needs numbers, bit operations need integers, `-` needs a signed number. Strings are joined by interpolation: \"{a}{b}\"."),
    ("E0402", "Missing fields. A struct literal must set every field; a struct pattern must mention every field or end with `..`."),
    ("E0403", "Unknown or repeated field in a struct literal or pattern."),
    ("E0404", "Wrong number of arguments in a call."),
    ("E0405", "Argument passing mode mismatch. `mut` and `own` parameters must be marked at the call site: `push(mut xs, 1)`, `consume(own buf)`."),
    ("E0406", "Unknown field."),
    ("E0408", "Assignment to something immutable. Use `var` for variables that change; parameters must be `mut x: T`; methods must take `mut self`."),
    ("E0409", "Unknown enum variant, or a variant whose enum cannot be determined. Qualify it: `Enum.Variant`."),
    ("E0411", "A type was used where a value is expected. Build a value with `Type { ... }` or call an associated function `Type.new(...)`."),
    ("E0412", "Range patterns (`1..=9`) need an integer or `Char` scrutinee."),
    ("E0413", "Variant pattern shape mismatch: wrong number of fields, or tuple/struct syntax mixed up."),
    ("E0414", "`?` applied to something that is not `Opt` or `Res`."),
    ("E0415", "`break value` is only allowed in `loop`; `for` and `while` always evaluate to `()`."),
    ("E0416", "Called something that is not a function."),
    ("E0417", "Indexing a type that cannot be indexed, or with more than one index."),
    ("E0418", "Wrong constructor syntax: struct variants use `Enum.Variant { field: value }`, tuple variants `Enum.Variant(value)`, enums cannot be built with `{ }` directly."),
    ("E0419", "The value cannot be iterated with `for`. Iterable: List, Set, Map (yields (key, value)), Array, Slice, Range, Str (chars), Bytes."),
    ("E0420", "An impl is missing required trait methods. The fix inserts stubs with the exact signatures."),
    ("E0421", "A method in a trait impl is not declared by the trait."),
    ("E0422", "A method in a trait impl does not match the trait's signature (parameter modes, types, return type)."),
    ("E0423", "Orphan rule / impl target: an impl must be in the module that defines the trait or the type; impls target concrete types."),
    ("E0424", "The same trait is implemented (or derived) more than once for a type."),
    ("E0425", "Unknown method or associated function. Methods come from `impl` blocks, derived traits, and the bounds of generic parameters."),
    ("E0426", "The method changes its receiver (`mut self`), so the receiver must be mutable: a `var`, a `mut` parameter, or `mut self`."),
    ("E0427", "Only Eq, Ord, Hash, Show, Clone, Default and Json can be derived."),
    ("E0428", "A type does not implement a required trait (from a generic bound, an operator, or a comparison). Derive it, implement it, or add a bound `[T: Trait]`."),
    ("E0430", "Non-exhaustive match: some values reach no arm. The fix appends the missing arms (with `todo()` bodies). Guarded arms (`p if cond`) never count as covering."),
    ("E0431", "A `let` or `for` pattern can fail to match. Destructure only irrefutable shapes (tuples, structs); use `match` for enums."),
    ("W0002", "Unreachable match arm: earlier arms already cover every value it matches."),
    ("W0003", "A `_` arm on an enum covers only a few variants; naming them makes the compiler flag variants added later."),
    ("E0432", "`?` cannot be used here: the enclosing function does not return `Opt`/`Res`, or the error type cannot be converted. Errors convert automatically into an enum with exactly one variant holding that error type, or through `impl From[E1] for E2`."),
    ("E0433", "`?` mixes `Opt` and `Res`. Convert explicitly: `x.ok_or(error)?` or `x.ok()?`."),
    ("E0434", "`ensures |r|` names the result of a function that returns nothing."),
    ("E0435", "A contract is violated by constant inputs known at compile time (a call with literal arguments, a struct literal, or a `requires` that is always false)."),
    ("E0437", "A `Res` value is discarded. Propagate it with `?`, handle it with `match`, or discard it explicitly with `let _ = ...`."),
    ("E0438", "An argument passed through the `...` of a variadic C function must be a number, `Bool`, `Char` or `Ptr[T]`: it is passed by its own type (`F32` as a double, narrower integers widened as C promotes them). Text and other heap values cannot cross; pass `s.to_c()` (a `Ptr[U8]`) or a pointer to a `@layout(c)` struct."),
    ("W0005", "A contract is always true and checks nothing."),
    ("E0440", "A function performs an effect its signature does not declare. Public functions declare all effects; private functions without an effect list have them inferred."),
    ("E0441", "`asm` and foreign (`extern`) calls must be written inside an `unsafe { }` block."),
    ("E0442", "Contracts (`requires`, `ensures`, `invariant`) and constant initializers must be pure: they cannot perform effects."),
    ("W0006", "A declared effect is never performed. Remove it so the signature stays exact."),
    ("W0007", "A string interpolates a lone number: `\"x{2}\"` is `\"x2\"`. A literal brace is written `\\{`, as in the counts of a regular expression: `\"x\\{2}\"`."),
    ("E0450", "A local is used after `own` moved it. The fix passes a copy instead: `own x.clone()`."),
    ("E0451", "A `mut` argument must be a mutable place: a `var`, a `mut` parameter, a field of one, or `self` in a `mut self` method."),
    ("E0452", "Exclusivity: within one call, a place passed `mut` or `own` (or a `mut self` receiver) cannot overlap any other place argument."),
    ("E0453", "A parameter taken by borrow or `mut` belongs to the caller and cannot be moved. Move a copy, or declare the parameter `own`."),
    ("E0454", "A closure cannot move a variable it captures. Move a copy with `.clone()`."),
    ("E0456", "A SIMD vector (`U8x16`, `I32x4`, `I64x2`, `F32x4`, `F64x2`) lives in a register: it can be a local, a parameter or a result, but not part of another type or value (a list or tuple of vectors, a struct field, an `Opt` of one, a closure that takes, returns or captures one). Keep vectors in locals, pass them as arguments, and take their lanes with `v.to_list()` or `v[i]`."),
    ("E0457", "The text of inline `asm` is wrong. `asm(\"...\")` takes a string literal of x86-64 instructions in Intel order, one per line or separated by `;`: `mov lea add sub and or xor cmp test imul shl shr sar neg not` and `nop pause mfence lfence sfence int3 cli sti hlt rdtsc`, over `rax`, `rcx`, `rdx`, immediates of 32 bits, memory `[base + index*scale + disp]` and the operands the string interpolates (`{x}`: integers, `Bool`, `Char` or `Ptr`, at most six). The other registers belong to the compiler, and control flow is not available. `asm` gives the final `rax` as an `Int`, runs only natively, and on AArch64 through the translation of the compiler's own code (where `cli`, `sti`, `hlt` and `rdtsc` have no equivalent)."),
    ("W0001", "Unused binding. Remove it, or prefix it with `_` to mark it as intentionally unused."),
    ("E0112", "A closure with an explicit return type must have a block body: `|x: Int| -> Int { x + 1 }`."),
    ("E0113", "`_` as a value stands for a closure parameter and is only allowed inside a call argument: `xs.map(_ * 2)`, `xs.fold(0, _ + _)` (one parameter per `_`, in order). Elsewhere, and inside an explicit closure, name the value or write the closure: `|x| x * 2`."),
];

pub fn explain(code: &str) -> Option<&'static str> {
    CODES.iter().find(|(c, _)| c.eq_ignore_ascii_case(code)).map(|(_, e)| *e)
}
