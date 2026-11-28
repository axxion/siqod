//! A generator of random well-typed Siqod programs with defined behaviour (6.3b), deterministic from a seed.
//!
//! A program is a prelude of helpers (bounded arithmetic, safe indexing and slicing), a few structs and enums, a
//! chain of functions (each may call the ones before it) whose bodies are random statements and expressions of the
//! types `Ty` lists, and a `main` that prints what every function returns for fixed arguments. Types are tracked while
//! the text is made, so every program checks. Behaviour is defined: integers stay below `BOUND` through `bnd`,
//! divisors are never zero, lists and strings are indexed through helpers, fixed-width arithmetic wraps, and floats
//! are clamped and never divided by zero. The only traps are the ones the generator asks for, in the last statement
//! of `main`, which it reports as the expected failure.
//!
//! The same text must give the same output and status on the interpreter, natively and on wasm: that is what
//! `diff.rs` checks.

use std::fmt::Write;

pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Rng {
        let mut r = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0xD1B5_4A32_D192_ED03);
        r.next();
        r
    }
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    pub fn below(&mut self, n: u64) -> u64 {
        self.next() % n.max(1)
    }
    pub fn range(&mut self, lo: i64, hi: i64) -> i64 {
        lo + self.below((hi - lo + 1) as u64) as i64
    }
    pub fn chance(&mut self, num: u64, den: u64) -> bool {
        self.below(den) < num
    }
    pub fn pick<'a, T>(&mut self, xs: &'a [T]) -> &'a T {
        &xs[self.below(xs.len() as u64) as usize]
    }
}

/// Fixed-width integer types the generator uses.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Width {
    I8,
    I16,
    I32,
    U8,
    U16,
    U32,
    U64,
}

impl Width {
    fn name(self) -> &'static str {
        match self {
            Width::I8 => "I8",
            Width::I16 => "I16",
            Width::I32 => "I32",
            Width::U8 => "U8",
            Width::U16 => "U16",
            Width::U32 => "U32",
            Width::U64 => "U64",
        }
    }
    fn signed(self) -> bool {
        matches!(self, Width::I8 | Width::I16 | Width::I32)
    }
    fn bits(self) -> u32 {
        match self {
            Width::I8 | Width::U8 => 8,
            Width::I16 | Width::U16 => 16,
            Width::I32 | Width::U32 => 32,
            Width::U64 => 64,
        }
    }
}

const WIDTHS: [Width; 7] = [Width::I8, Width::I16, Width::I32, Width::U8, Width::U16, Width::U32, Width::U64];

#[derive(Clone, PartialEq, Debug)]
pub enum Ty {
    Int,
    Float,
    Bool,
    Str,
    Ints,
    Strs,
    Floats,
    OptInt,
    Pair,
    Rec(usize),
    Sum(usize),
    Wide(Width),
    Clo,
    /// `Map[Int, Int]`: has no `Show`, so it lives in function bodies only.
    Map,
}

impl Ty {
    fn text(&self, g: &Gen) -> String {
        match self {
            Ty::Int => "Int".into(),
            Ty::Float => "Float".into(),
            Ty::Bool => "Bool".into(),
            Ty::Str => "Str".into(),
            Ty::Ints => "List[Int]".into(),
            Ty::Strs => "List[Str]".into(),
            Ty::Floats => "List[Float]".into(),
            Ty::OptInt => "Opt[Int]".into(),
            Ty::Pair => "(Int, Str)".into(),
            Ty::Rec(i) => g.recs[*i].name.clone(),
            Ty::Sum(i) => g.sums[*i].name.clone(),
            Ty::Wide(w) => w.name().into(),
            Ty::Clo => "|Int| -> Int".into(),
            Ty::Map => "Map[Int, Int]".into(),
        }
    }
}

struct RecDef {
    name: String,
    fields: Vec<(String, Ty)>,
}

struct SumDef {
    name: String,
    /// Variant name, and its fields (a name for struct variants, none for tuple variants).
    variants: Vec<(String, Vec<(Option<String>, Ty)>)>,
}

#[derive(Clone)]
struct Var {
    name: String,
    ty: Ty,
    mutable: bool,
}

#[derive(Clone, Default)]
struct Scope {
    vars: Vec<Var>,
    /// `return` is allowed (not inside a closure).
    can_return: bool,
}

impl Scope {
    fn of(&self, ty: &Ty) -> Vec<&Var> {
        self.vars.iter().filter(|v| &v.ty == ty).collect()
    }
}

struct FnDef {
    name: String,
    params: Vec<Ty>,
    ret: Ty,
}

pub struct Gen {
    rng: Rng,
    counter: usize,
    recs: Vec<RecDef>,
    sums: Vec<SumDef>,
    fns: Vec<FnDef>,
    cur_ret: Option<Ty>,
    /// Expressions made so far: a runaway recursion is a bug of the generator and ends in a panic, not a stack overflow.
    nodes: usize,
}

const WORDS: [&str; 10] = ["a", "ab", "xyz", "Hello", "  pad ", "é日本", "q,r,s", "one two", "", "ZzZ"];

/// What a generated program is expected to end with.
#[derive(Debug, Clone, PartialEq)]
pub enum Expect {
    Finishes,
    /// A trap, with the text of its message.
    Traps(&'static str),
}

pub struct Program {
    pub source: String,
    pub expect: Expect,
}

const PRELUDE: &str = r#"fn bnd(x:Int)->Int{
x%1000003
}
fn clampf(x:Float)->Float{
if x>1000000.0{
1000000.0
}else if x<-1000000.0{
-1000000.0
}else{
x
}
}
fn at(xs:List[Int],i:Int)->Int{
if xs.is_empty(){
0
}else{
xs[abs(i%xs.len())]
}
}
fn sub(s:Str,i:Int,j:Int)->Str{
let n=s.len()
let a=abs(i%(n+1))
let b=a+abs(j%(n-a+1))
s[a..b]
}
fn no()->Opt[Int]{
none
}
fn pick[T](c:Bool,a:T,b:T)->T{
if c{
a
}else{
b
}
}
trait Scale{
fn scale(self,k:Int)->Self
}
impl Scale for Int{
fn scale(self,k:Int)->Int{
bnd(self*k)
}
}
impl Scale for Float{
fn scale(self,k:Int)->Float{
clampf(self*k.to[Float]())
}
}
impl Scale for Str{
fn scale(self,k:Int)->Str{
self.repeat(abs(k)%3)
}
}
fn twice[T:Scale](x:T,k:Int)->T{
x.scale(k).scale(2)
}
"#;

impl Gen {
    pub fn new(seed: u64) -> Gen {
        Gen { rng: Rng::new(seed), counter: 0, recs: vec![], sums: vec![], fns: vec![], cur_ret: None, nodes: 0 }
    }

    fn fresh(&mut self, base: &str) -> String {
        self.counter += 1;
        format!("{base}{}", self.counter)
    }

    fn chance(&mut self, num: u64, den: u64) -> bool {
        self.rng.chance(num, den)
    }

    // ------------------------------------------------------------------ types
    fn field_ty(&mut self) -> Ty {
        self.rng.pick(&[Ty::Int, Ty::Int, Ty::Float, Ty::Str, Ty::Bool, Ty::Ints, Ty::OptInt]).clone()
    }

    fn any_ty(&mut self) -> Ty {
        let mut pool = vec![Ty::Int, Ty::Int, Ty::Float, Ty::Bool, Ty::Str, Ty::Ints, Ty::Strs, Ty::Floats, Ty::OptInt, Ty::Pair, Ty::Clo];
        pool.push(Ty::Wide(*self.rng.pick(&WIDTHS)));
        for i in 0..self.recs.len() {
            pool.push(Ty::Rec(i));
        }
        for i in 0..self.sums.len() {
            pool.push(Ty::Sum(i));
        }
        self.rng.pick(&pool).clone()
    }

    /// Types a function may return or print.
    fn value_ty(&mut self) -> Ty {
        loop {
            let t = self.any_ty();
            if t != Ty::Clo || self.chance(1, 4) {
                return t;
            }
        }
    }

    // ------------------------------------------------------------------ definitions
    fn gen_types(&mut self, out: &mut String) {
        for i in 0..self.rng.range(1, 2) {
            let name = format!("R{i}");
            let mut fields = vec![];
            for k in 0..self.rng.range(1, 4) {
                fields.push((format!("f{k}"), self.field_ty()));
            }
            self.recs.push(RecDef { name, fields });
        }
        for i in 0..self.rng.range(1, 2) {
            let name = format!("E{i}");
            let mut variants = vec![];
            for k in 0..self.rng.range(2, 4) {
                let vname = format!("V{k}");
                let kind = self.rng.below(3);
                let mut fields = vec![];
                match kind {
                    0 => {}
                    1 => {
                        for _ in 0..self.rng.range(1, 2) {
                            fields.push((None, self.field_ty_flat()));
                        }
                    }
                    _ => {
                        for j in 0..self.rng.range(1, 2) {
                            fields.push((Some(format!("g{j}")), self.field_ty_flat()));
                        }
                    }
                }
                variants.push((vname, fields));
            }
            self.sums.push(SumDef { name, variants });
        }
        for r in &self.recs {
            let _ = writeln!(out, "@derive(Eq,Show)\nstruct {}{{", r.name);
            for (n, t) in &r.fields {
                let _ = writeln!(out, "{n}:{}", t.text(self));
            }
            let _ = writeln!(out, "}}");
        }
        for s in &self.sums {
            let _ = writeln!(out, "@derive(Eq,Show)\nenum {}{{", s.name);
            for (v, fs) in &s.variants {
                if fs.is_empty() {
                    let _ = writeln!(out, "{v}");
                } else if fs[0].0.is_some() {
                    let body: Vec<String> = fs.iter().map(|(n, t)| format!("{}:{}", n.as_ref().unwrap(), t.text(self))).collect();
                    let _ = writeln!(out, "{v}{{{}}}", body.join(","));
                } else {
                    let body: Vec<String> = fs.iter().map(|(_, t)| t.text(self)).collect();
                    let _ = writeln!(out, "{v}({})", body.join(","));
                }
            }
            let _ = writeln!(out, "}}");
        }
    }

    fn field_ty_flat(&mut self) -> Ty {
        self.rng.pick(&[Ty::Int, Ty::Float, Ty::Str, Ty::Bool]).clone()
    }

    // ------------------------------------------------------------------ expressions
    fn lit_int(&mut self) -> String {
        let n = match self.rng.below(6) {
            0 => 0,
            1 => 1,
            2 => -1,
            3 => self.rng.range(-9, 9),
            4 => self.rng.range(-1000, 1000),
            _ => self.rng.range(-100000, 100000),
        };
        if n < 0 { format!("({n})") } else { n.to_string() }
    }

    fn lit_float(&mut self) -> String {
        let pool = ["0.0", "1.0", "0.5", "2.25", "3.75", "100.0", "0.1", "1e3", "123456.789", "0.001"];
        let s = *self.rng.pick(&pool);
        if self.chance(1, 4) { format!("(-{s})") } else { s.to_string() }
    }

    fn lit_str(&mut self) -> String {
        let w = *self.rng.pick(&WORDS);
        format!("\"{w}\"")
    }

    fn expr(&mut self, t: &Ty, d: u32, sc: &Scope) -> String {
        match t {
            Ty::Int => self.int_expr(d, sc),
            Ty::Float => self.float_expr(d, sc),
            Ty::Bool => self.bool_expr(d, sc),
            Ty::Str => self.str_expr(d, sc),
            Ty::Ints => self.ints_expr(d, sc),
            Ty::Strs => self.strs_expr(d, sc),
            Ty::Floats => self.floats_expr(d, sc),
            Ty::OptInt => self.opt_expr(d, sc),
            Ty::Pair => self.pair_expr(d, sc),
            Ty::Rec(i) => self.rec_expr(*i, d, sc),
            Ty::Sum(i) => self.sum_expr(*i, d, sc),
            Ty::Wide(w) => self.wide_expr(*w, d, sc),
            Ty::Clo => self.clo_expr(d, sc),
            Ty::Map => "Map.new()".to_string(),
        }
    }

    /// A variable of type `t` in scope, a call of a function that returns `t`, or a conditional, as an alternative to a
    /// leaf; empty when none applies.
    fn common(&mut self, t: &Ty, d: u32, sc: &Scope) -> Option<String> {
        self.nodes += 1;
        assert!(self.nodes < 60_000, "the generator ran away (depth {d}, type {t:?})");
        let vs = sc.of(t);
        let calls: Vec<usize> = (0..self.fns.len()).filter(|&i| &self.fns[i].ret == t).collect();
        let k = self.rng.below(10);
        if k < 4 && !vs.is_empty() {
            let v = vs[self.rng.below(vs.len() as u64) as usize].name.clone();
            return Some(v);
        }
        if d > 0 && k < 6 && !calls.is_empty() {
            let f = calls[self.rng.below(calls.len() as u64) as usize];
            let params = self.fns[f].params.clone();
            let args: Vec<String> = params.iter().map(|p| self.expr(p, d - 1, sc)).collect();
            return Some(format!("{}({})", self.fns[f].name, args.join(",")));
        }
        if d > 0 && k == 6 && *t != Ty::Clo {
            let c = self.bool_expr(d - 1, sc);
            let a = self.expr(t, d - 1, sc);
            let b = self.expr(t, d - 1, sc);
            return Some(if self.chance(1, 2) { format!("(if {c}{{{a}}}else{{{b}}})") } else { format!("pick({c},{a},{b})") });
        }
        None
    }

    fn int_expr(&mut self, d: u32, sc: &Scope) -> String {
        if let Some(e) = self.common(&Ty::Int, d, sc) {
            return e;
        }
        if d == 0 {
            return self.lit_int();
        }
        let a = || ();
        let _ = a;
        match self.rng.below(24) {
            0 | 1 => self.lit_int(),
            2 | 3 => {
                let (x, y) = (self.int_expr(d - 1, sc), self.int_expr(d - 1, sc));
                format!("bnd({x}+{y})")
            }
            4 => {
                let (x, y) = (self.int_expr(d - 1, sc), self.int_expr(d - 1, sc));
                format!("bnd({x}-{y})")
            }
            5 | 6 => {
                let (x, y) = (self.int_expr(d - 1, sc), self.int_expr(d - 1, sc));
                format!("bnd({x}*{y})")
            }
            7 => {
                let (x, y) = (self.int_expr(d - 1, sc), self.int_expr(d - 1, sc));
                format!("({x}/(abs({y})+1))")
            }
            8 => {
                let (x, y) = (self.int_expr(d - 1, sc), self.int_expr(d - 1, sc));
                format!("({x}%(abs({y})+1))")
            }
            9 => {
                let (x, y) = (self.int_expr(d - 1, sc), self.int_expr(d - 1, sc));
                format!("bnd({x}<<(abs({y})%5))")
            }
            10 => {
                let (x, y) = (self.int_expr(d - 1, sc), self.int_expr(d - 1, sc));
                format!("({x}>>(abs({y})%5))")
            }
            11 => {
                let (x, y) = (self.int_expr(d - 1, sc), self.int_expr(d - 1, sc));
                let op = *self.rng.pick(&["&", "|", "^"]);
                format!("({x}{op}{y})")
            }
            12 => {
                let (x, y) = (self.int_expr(d - 1, sc), self.int_expr(d - 1, sc));
                let f = *self.rng.pick(&["min", "max", "gcd"]);
                format!("{f}({x},{y})")
            }
            13 => format!("abs({})", self.int_expr(d - 1, sc)),
            14 => format!("pow({}%10,abs({})%4)", self.int_expr(d - 1, sc), self.int_expr(d - 1, sc)),
            15 => format!("{}.len()", self.str_expr(d - 1, sc)),
            16 => {
                let xs = self.ints_expr(d - 1, sc);
                match self.rng.below(4) {
                    0 => format!("{xs}.len()"),
                    1 => format!("{xs}.sum()"),
                    2 => format!("at({xs},{})", self.int_expr(d - 1, sc)),
                    _ => format!("{xs}.fold(0,|a,b|bnd(a*3+b))"),
                }
            }
            17 => format!("{}.unwrap_or({})", self.opt_expr(d - 1, sc), self.int_expr(d - 1, sc)),
            18 => {
                let p = self.pair_expr(d - 1, sc);
                format!("({p}).0")
            }
            19 => {
                // a float truncated toward zero
                format!("clampf({}).to[Int]()", self.float_expr(d - 1, sc))
            }
            20 => {
                let ws = *self.rng.pick(&WIDTHS);
                let w = self.wide_expr(ws, d - 1, sc);
                if ws == Width::U64 { format!("({w}%1000003).to[Int]()") } else { format!("{w}.to[Int]()") }
            }
            21 => {
                let c = self.clo_expr(d - 1, sc);
                format!("({c})({})", self.int_expr(d - 1, sc))
            }
            22 => self.field_access(&Ty::Int, d, sc).unwrap_or_else(|| self.lit_int()),
            _ => format!("twice({},{})", self.int_expr(d - 1, sc), self.int_expr(d - 1, sc)),
        }
    }

    /// `v.field` of a record variable in scope whose field has type `t`.
    fn field_access(&mut self, t: &Ty, _d: u32, sc: &Scope) -> Option<String> {
        let mut cands = vec![];
        for v in &sc.vars {
            if let Ty::Rec(i) = v.ty {
                for (f, ft) in &self.recs[i].fields {
                    if ft == t {
                        cands.push(format!("{}.{}", v.name, f));
                    }
                }
            }
        }
        if cands.is_empty() { None } else { Some(cands[self.rng.below(cands.len() as u64) as usize].clone()) }
    }

    fn float_expr(&mut self, d: u32, sc: &Scope) -> String {
        if let Some(e) = self.common(&Ty::Float, d, sc) {
            return e;
        }
        if d == 0 {
            return self.lit_float();
        }
        match self.rng.below(12) {
            0 | 1 => self.lit_float(),
            2 | 3 => format!("clampf({}+{})", self.float_expr(d - 1, sc), self.float_expr(d - 1, sc)),
            4 => format!("clampf({}-{})", self.float_expr(d - 1, sc), self.float_expr(d - 1, sc)),
            5 | 6 => format!("clampf({}*{})", self.float_expr(d - 1, sc), self.float_expr(d - 1, sc)),
            7 => {
                let b = self.float_expr(d - 1, sc);
                format!("clampf({}/({b}*{b}+1.0))", self.float_expr(d - 1, sc))
            }
            8 => format!("{}.to[Float]()", self.int_expr(d - 1, sc)),
            9 => format!("twice({},{})", self.float_expr(d - 1, sc), self.int_expr(d - 1, sc)),
            10 => {
                let xs = self.floats_expr(d - 1, sc);
                format!("{xs}.fold(0.0,|a,b|clampf(a+b))")
            }
            _ => self.field_access(&Ty::Float, d, sc).unwrap_or_else(|| self.lit_float()),
        }
    }

    fn bool_expr(&mut self, d: u32, sc: &Scope) -> String {
        if let Some(e) = self.common(&Ty::Bool, d, sc) {
            return e;
        }
        if d == 0 {
            return if self.chance(1, 2) { "true".into() } else { "false".into() };
        }
        match self.rng.below(14) {
            0 => if self.chance(1, 2) { "true".into() } else { "false".into() },
            1..=3 => {
                let op = *self.rng.pick(&["<", "<=", ">", ">=", "==", "!="]);
                format!("({}{op}{})", self.int_expr(d - 1, sc), self.int_expr(d - 1, sc))
            }
            4 => {
                let op = *self.rng.pick(&["<", "<=", ">", ">=", "=="]);
                format!("({}{op}{})", self.float_expr(d - 1, sc), self.float_expr(d - 1, sc))
            }
            5 => format!("({} and {})", self.bool_expr(d - 1, sc), self.bool_expr(d - 1, sc)),
            6 => format!("({} or {})", self.bool_expr(d - 1, sc), self.bool_expr(d - 1, sc)),
            7 => format!("(not {})", self.bool_expr(d - 1, sc)),
            8 => {
                let f = *self.rng.pick(&["contains", "starts_with", "ends_with"]);
                format!("{}.{f}({})", self.str_expr(d - 1, sc), self.str_expr(d - 1, sc))
            }
            9 => {
                let op = *self.rng.pick(&["<", "==", "!=", ">="]);
                format!("({}{op}{})", self.str_expr(d - 1, sc), self.str_expr(d - 1, sc))
            }
            10 => format!("{}.contains({})", self.ints_expr(d - 1, sc), self.int_expr(d - 1, sc)),
            11 => {
                let f = *self.rng.pick(&["any", "all"]);
                let x = self.fresh("x");
                format!("{}.{f}(|{x}|{})", self.ints_expr(d - 1, sc), self.pred_body(&x, d - 1, sc))
            }
            12 => format!("{}.is_some()", self.opt_expr(d - 1, sc)),
            _ => {
                if let Some(Ty::Rec(i)) = sc.vars.iter().map(|v| v.ty.clone()).find(|t| matches!(t, Ty::Rec(_))) {
                    let a = self.rec_expr(i, d - 1, sc);
                    let b = self.rec_expr(i, d - 1, sc);
                    format!("({a}=={b})")
                } else {
                    format!("({}=={})", self.opt_expr(d - 1, sc), self.opt_expr(d - 1, sc))
                }
            }
        }
    }

    /// A boolean over the closure parameter `x` (an `Int`) and the variables in scope.
    fn pred_body(&mut self, x: &str, d: u32, sc: &Scope) -> String {
        let mut inner = sc.clone();
        inner.can_return = false;
        inner.vars.push(Var { name: x.to_string(), ty: Ty::Int, mutable: false });
        let op = *self.rng.pick(&["<", "<=", ">", ">=", "==", "!="]);
        let rhs = self.int_expr(d.min(2), &inner);
        format!("(bnd({x}*{})%7{op}{rhs}%7)", self.rng.range(1, 9))
    }

    fn int_body(&mut self, x: &str, d: u32, sc: &Scope) -> String {
        let mut inner = sc.clone();
        inner.can_return = false;
        inner.vars.push(Var { name: x.to_string(), ty: Ty::Int, mutable: false });
        let body = self.int_expr(d.min(3), &inner);
        format!("bnd({x}+{body})")
    }

    fn str_expr(&mut self, d: u32, sc: &Scope) -> String {
        if let Some(e) = self.common(&Ty::Str, d, sc) {
            return e;
        }
        if d == 0 {
            return self.lit_str();
        }
        match self.rng.below(18) {
            0 | 1 => self.lit_str(),
            2 | 3 => format!("({}+{})", self.str_expr(d - 1, sc), self.str_expr(d - 1, sc)),
            4 => {
                let (a, b) = (self.int_expr(d - 1, sc), self.str_expr(d - 1, sc));
                format!("\"{{{a}}}-{{{b}}}\"")
            }
            5 => {
                let (a, b) = (self.float_expr(d - 1, sc), self.bool_expr(d - 1, sc));
                format!("\"{{{a}}} {{{b}}}\"")
            }
            6 => {
                let f = *self.rng.pick(&["upper", "lower", "trim", "rev", "swapcase"]);
                format!("{}.{f}()", self.str_expr(d - 1, sc))
            }
            7 => format!("{}.repeat(abs({})%4)", self.str_expr(d - 1, sc), self.int_expr(d - 1, sc)),
            8 => format!("{}.replace(\"a\",\"bb\")", self.str_expr(d - 1, sc)),
            9 => format!("sub({},{},{})", self.str_expr(d - 1, sc), self.int_expr(d - 1, sc), self.int_expr(d - 1, sc)),
            10 => format!("{}.join(\"-\")", self.strs_expr(d - 1, sc)),
            11 => format!("{}.map(|y|\"{{y}}\").join(\",\")", self.ints_expr(d - 1, sc)),
            12 => {
                let o = self.opt_expr(d - 1, sc);
                format!("(if {o}.is_some(){{\"S\"}}else{{\"N\"}})")
            }
            13 => {
                let p = self.pair_expr(d - 1, sc);
                format!("({p}).1")
            }
            14 => format!("abs({}).hex()", self.int_expr(d - 1, sc)),
            15 => format!("twice({},{})", self.str_expr(d - 1, sc), self.int_expr(d - 1, sc)),
            16 => {
                let i = self.int_expr(d - 1, sc);
                format!("\"{{Char.try_from_code(65+abs({i})%26).unwrap_or('?')}}\"")
            }
            _ => self.field_access(&Ty::Str, d, sc).unwrap_or_else(|| self.lit_str()),
        }
    }

    fn ints_expr(&mut self, d: u32, sc: &Scope) -> String {
        if let Some(e) = self.common(&Ty::Ints, d, sc) {
            return e;
        }
        if d == 0 {
            let n = self.rng.range(1, 4);
            let xs: Vec<String> = (0..n).map(|_| self.lit_int()).collect();
            return format!("[{}]", xs.join(","));
        }
        match self.rng.below(20) {
            0 | 1 => {
                let n = self.rng.range(1, 5);
                let xs: Vec<String> = (0..n).map(|_| self.int_expr(d - 1, sc)).collect();
                format!("[{}]", xs.join(","))
            }
            2 => format!("(0..abs({})%7)", self.int_expr(d - 1, sc)),
            3 | 4 => {
                let x = self.fresh("x");
                let body = self.int_body(&x, d, sc);
                format!("{}.map(|{x}|{body})", self.ints_expr(d - 1, sc))
            }
            5 => {
                let x = self.fresh("x");
                let body = self.pred_body(&x, d, sc);
                format!("{}.filter(|{x}|{body})", self.ints_expr(d - 1, sc))
            }
            6 => format!("{}.sorted()", self.ints_expr(d - 1, sc)),
            7 => format!("{}.reversed()", self.ints_expr(d - 1, sc)),
            8 => format!("({}+{})", self.ints_expr(d - 1, sc), self.ints_expr(d - 1, sc)),
            9 => format!("{}.take(abs({})%4)", self.ints_expr(d - 1, sc), self.int_expr(d - 1, sc)),
            10 => format!("{}.drop(abs({})%4)", self.ints_expr(d - 1, sc), self.int_expr(d - 1, sc)),
            11 => format!("{}.unique()", self.ints_expr(d - 1, sc)),
            12 => format!("{}.zip({}).map(|p|bnd(p.0*2+p.1))", self.ints_expr(d - 1, sc), self.ints_expr(d - 1, sc)),
            13 => format!("{}.enumerate().map(|(i,x)|bnd(i*x))", self.ints_expr(d - 1, sc)),
            14 => format!("{}.windows(2).map(|w|bnd(w[0]-w[1]))", self.ints_expr(d - 1, sc)),
            15 => format!("{}.chunks(2).map(|c|c.sum())", self.ints_expr(d - 1, sc)),
            16 => format!("{}.flat_map(|x|[x,bnd(x+1)])", self.ints_expr(d - 1, sc)),
            17 => format!("{}.chars().map(|c|c.code())", self.str_expr(d - 1, sc)),
            18 => format!("{}.sort_by(|x|bnd(0-x))", self.ints_expr(d - 1, sc)),
            _ => self.field_access(&Ty::Ints, d, sc).unwrap_or_else(|| "[1,2,3]".to_string()),
        }
    }

    fn strs_expr(&mut self, d: u32, sc: &Scope) -> String {
        if let Some(e) = self.common(&Ty::Strs, d, sc) {
            return e;
        }
        if d == 0 {
            return format!("[{},{}]", self.lit_str(), self.lit_str());
        }
        match self.rng.below(7) {
            0 => format!("[{},{},{}]", self.str_expr(d - 1, sc), self.str_expr(d - 1, sc), self.str_expr(d - 1, sc)),
            1 => format!("{}.split(\",\")", self.str_expr(d - 1, sc)),
            2 => format!("{}.map(|y|\"<{{y}}>\")", self.ints_expr(d - 1, sc)),
            3 => format!("{}.sorted()", self.strs_expr(d - 1, sc)),
            4 => format!("{}.chars().map(|c|\"{{c}}\")", self.str_expr(d - 1, sc)),
            5 => format!("({}+{})", self.strs_expr(d - 1, sc), self.strs_expr(d - 1, sc)),
            _ => format!("{}.split(\"\")", self.str_expr(d - 1, sc)),
        }
    }

    fn floats_expr(&mut self, d: u32, sc: &Scope) -> String {
        if let Some(e) = self.common(&Ty::Floats, d, sc) {
            return e;
        }
        if d == 0 {
            return format!("[{},{}]", self.lit_float(), self.lit_float());
        }
        match self.rng.below(4) {
            0 => format!("[{},{},{}]", self.float_expr(d - 1, sc), self.float_expr(d - 1, sc), self.float_expr(d - 1, sc)),
            1 => format!("{}.map(|y|clampf(y.to[Float]()/3.0))", self.ints_expr(d - 1, sc)),
            2 => format!("{}.map(|y|clampf(y*y))", self.floats_expr(d - 1, sc)),
            _ => format!("({}+{})", self.floats_expr(d - 1, sc), self.floats_expr(d - 1, sc)),
        }
    }

    fn opt_expr(&mut self, d: u32, sc: &Scope) -> String {
        if let Some(e) = self.common(&Ty::OptInt, d, sc) {
            return e;
        }
        if d == 0 {
            return if self.chance(1, 3) { "no()".into() } else { format!("some({})", self.lit_int()) };
        }
        match self.rng.below(8) {
            0 => "no()".into(),
            1 | 2 => format!("some({})", self.int_expr(d - 1, sc)),
            3 => format!("{}.get(abs({})%5)", self.ints_expr(d - 1, sc), self.int_expr(d - 1, sc)),
            4 => format!("{}.first()", self.ints_expr(d - 1, sc)),
            5 => format!("{}.max()", self.ints_expr(d - 1, sc)),
            6 => format!("{}.parse_int()", self.str_expr(d - 1, sc)),
            _ => self.field_access(&Ty::OptInt, d, sc).unwrap_or_else(|| "no()".to_string()),
        }
    }

    fn pair_expr(&mut self, d: u32, sc: &Scope) -> String {
        if let Some(e) = self.common(&Ty::Pair, d, sc) {
            return e;
        }
        if d == 0 {
            return format!("({},{})", self.lit_int(), self.lit_str());
        }
        match self.rng.below(3) {
            0 => format!("({},{})", self.int_expr(d - 1, sc), self.str_expr(d - 1, sc)),
            1 => format!("({},\"p\")", self.int_expr(d - 1, sc)),
            _ => {
                let xs = self.ints_expr(d - 1, sc);
                format!("({xs}.len(),{}.join(\"\"))", self.strs_expr(d - 1, sc))
            }
        }
    }

    fn rec_expr(&mut self, i: usize, d: u32, sc: &Scope) -> String {
        if let Some(e) = self.common(&Ty::Rec(i), d, sc) {
            return e;
        }
        let fields = self.recs[i].fields.clone();
        let parts: Vec<String> = fields.iter().map(|(n, t)| format!("{n}:{}", self.expr(t, d.saturating_sub(1), sc))).collect();
        format!("{}{{{}}}", self.recs[i].name, parts.join(","))
    }

    fn sum_expr(&mut self, i: usize, d: u32, sc: &Scope) -> String {
        if let Some(e) = self.common(&Ty::Sum(i), d, sc) {
            return e;
        }
        let variants = self.sums[i].variants.clone();
        let (v, fs) = self.rng.pick(&variants).clone();
        let name = self.sums[i].name.clone();
        if fs.is_empty() {
            format!("{name}.{v}")
        } else if fs[0].0.is_some() {
            let parts: Vec<String> = fs.iter().map(|(n, t)| format!("{}:{}", n.as_ref().unwrap(), self.expr(t, d.saturating_sub(1), sc))).collect();
            format!("{name}.{v}{{{}}}", parts.join(","))
        } else {
            let parts: Vec<String> = fs.iter().map(|(_, t)| self.expr(t, d.saturating_sub(1), sc)).collect();
            format!("{name}.{v}({})", parts.join(","))
        }
    }

    /// An expression of type `t` computed from a record or enum value (`match`, field reads), when one is in scope.
    fn clo_expr(&mut self, d: u32, sc: &Scope) -> String {
        if let Some(e) = self.common(&Ty::Clo, d, sc) {
            return e;
        }
        let x = self.fresh("x");
        if d == 0 {
            return format!("|{x}|bnd({x}+{})", self.lit_int());
        }
        let body = self.int_body(&x, d - 1, sc);
        format!("|{x}|{body}")
    }

    fn wide_expr(&mut self, w: Width, d: u32, sc: &Scope) -> String {
        let t = Ty::Wide(w);
        if let Some(e) = self.common(&t, d, sc) {
            return e;
        }
        let from_int = |g: &mut Gen, d: u32, sc: &Scope| -> String {
            let e = g.int_expr(d, sc);
            let bits = w.bits();
            match (w.signed(), bits) {
                (true, _) => format!("({e}%{}).to[{}]()", 1u64 << (bits - 1), w.name()),
                (false, 64) => format!("abs({e}).to[U64]()"),
                (false, _) => format!("(abs({e})%{}).to[{}]()", 1u64 << bits, w.name()),
            }
        };
        if d == 0 {
            return from_int(self, 0, sc);
        }
        match self.rng.below(9) {
            0 | 1 => from_int(self, d - 1, sc),
            2 => format!("{}.wrap_add({})", self.wide_expr(w, d - 1, sc), self.wide_expr(w, d - 1, sc)),
            3 => format!("{}.wrap_sub({})", self.wide_expr(w, d - 1, sc), self.wide_expr(w, d - 1, sc)),
            4 => format!("{}.wrap_mul({})", self.wide_expr(w, d - 1, sc), self.wide_expr(w, d - 1, sc)),
            5 => {
                let op = *self.rng.pick(&["&", "|", "^"]);
                format!("({}{op}{})", self.wide_expr(w, d - 1, sc), self.wide_expr(w, d - 1, sc))
            }
            6 => format!("({}>>{})", self.wide_expr(w, d - 1, sc), self.rng.range(0, 4)),
            7 => {
                if w.signed() {
                    format!("({}/{})", self.wide_expr(w, d - 1, sc), self.rng.range(2, 9))
                } else {
                    format!("({}/({}|1))", self.wide_expr(w, d - 1, sc), self.wide_expr(w, d - 1, sc))
                }
            }
            _ => {
                if w == Width::U64 {
                    format!("{}.wrap_mul(18446744073709551557)", self.wide_expr(w, d - 1, sc))
                } else {
                    from_int(self, d - 1, sc)
                }
            }
        }
    }

    // ------------------------------------------------------------------ statements
    fn block(&mut self, ret: &Ty, sc: &mut Scope, d: u32, stmts: u64, out: &mut String) {
        let base = sc.vars.len();
        for _ in 0..stmts {
            self.stmt(sc, d, out);
        }
        let e = self.expr(ret, d, sc);
        out.push_str(&e);
        out.push('\n');
        sc.vars.truncate(base);
    }

    fn stmt(&mut self, sc: &mut Scope, d: u32, out: &mut String) {
        match self.rng.below(16) {
            0..=3 => {
                let t = self.value_ty();
                let n = self.fresh("v");
                let e = self.expr(&t, d, sc);
                let _ = writeln!(out, "let {n}={e}");
                sc.vars.push(Var { name: n, ty: t, mutable: false });
            }
            4 | 5 => {
                // an accumulator over a counted loop
                let t = self.rng.pick(&[Ty::Int, Ty::Str, Ty::Ints, Ty::Float]).clone();
                let n = self.fresh("a");
                let init = self.expr(&t, d.min(2), sc);
                let i = self.fresh("i");
                let k = self.rng.range(1, 6);
                let _ = writeln!(out, "var {n}={init}");
                let mut inner = sc.clone();
                inner.vars.push(Var { name: i.clone(), ty: Ty::Int, mutable: false });
                let step = match t {
                    Ty::Int => format!("{n}=bnd({n}*3+{})", self.int_expr(d.min(2), &inner)),
                    Ty::Str => format!("{n}={n}+{}", self.str_expr(d.min(2), &inner)),
                    Ty::Float => format!("{n}=clampf({n}+{})", self.float_expr(d.min(2), &inner)),
                    _ => format!("{n}.push({})", self.int_expr(d.min(2), &inner)),
                };
                let _ = writeln!(out, "for {i} in 0..{k}{{\n{step}\n}}");
                sc.vars.push(Var { name: n, ty: t, mutable: true });
            }
            6 => {
                // a while loop with a counter, with an early exit
                let n = self.fresh("w");
                let c = self.fresh("c");
                let k = self.rng.range(1, 6);
                let _ = writeln!(out, "var {n}=0\nvar {c}=0\nwhile {c}<{k}{{");
                let mut inner = sc.clone();
                inner.vars.push(Var { name: c.clone(), ty: Ty::Int, mutable: false });
                let e = self.int_expr(d.min(2), &inner);
                let _ = writeln!(out, "{n}=bnd({n}+{e})");
                if self.chance(1, 3) {
                    let cond = self.bool_expr(1, &inner);
                    let _ = writeln!(out, "if {cond}{{\nbreak\n}}");
                }
                if self.chance(1, 4) {
                    let cond = self.bool_expr(1, &inner);
                    let _ = writeln!(out, "{c}+=1\nif {cond}{{\ncontinue\n}}\n{n}={n}+1");
                } else {
                    let _ = writeln!(out, "{c}+=1");
                }
                let _ = writeln!(out, "}}");
                sc.vars.push(Var { name: n, ty: Ty::Int, mutable: true });
            }
            7 => {
                // assignment under a condition
                let vs: Vec<Var> = sc.vars.iter().filter(|v| v.mutable && matches!(v.ty, Ty::Int | Ty::Str | Ty::Float)).cloned().collect();
                if let Some(v) = vs.get(self.rng.below(vs.len().max(1) as u64) as usize) {
                    let c = self.bool_expr(d.min(2), sc);
                    let a = self.expr(&v.ty, d.min(2), sc);
                    let b = self.expr(&v.ty, d.min(2), sc);
                    let _ = writeln!(out, "if {c}{{\n{}={a}\n}}else{{\n{}={b}\n}}", v.name, v.name);
                }
            }
            8 => {
                // a map used as a counter table
                let m = self.fresh("m");
                let _ = writeln!(out, "var {m}:Map[Int,Int]=Map.new()");
                let i = self.fresh("i");
                let mut inner = sc.clone();
                inner.vars.push(Var { name: i.clone(), ty: Ty::Int, mutable: false });
                let k = self.int_expr(d.min(2), &inner);
                let v = self.int_expr(d.min(2), &inner);
                let _ = writeln!(out, "for {i} in 0..{}{{\n{m}[abs({k})%5]+=1\n{m}[abs({v})%7]={v}\n}}", self.rng.range(1, 6));
                let r = self.fresh("v");
                let how = self.rng.below(4);
                let (ty, e) = match how {
                    0 => (Ty::Int, format!("{m}.len()")),
                    1 => (Ty::Ints, format!("{m}.keys()")),
                    2 => (Ty::Ints, format!("{m}.values()")),
                    _ => (Ty::Int, format!("{m}.get(abs({})%5).unwrap_or(-1)", self.int_expr(1, sc))),
                };
                let _ = writeln!(out, "let {r}={e}");
                sc.vars.push(Var { name: r, ty, mutable: false });
            }
            9 => {
                // update a field of a record variable
                let recs: Vec<Var> = sc.vars.iter().filter(|v| v.mutable && matches!(v.ty, Ty::Rec(_))).cloned().collect();
                if recs.is_empty() {
                    let i = self.rng.below(self.recs.len() as u64) as usize;
                    let n = self.fresh("r");
                    let e = self.rec_expr(i, d.min(2), sc);
                    let _ = writeln!(out, "var {n}={e}");
                    sc.vars.push(Var { name: n, ty: Ty::Rec(i), mutable: true });
                } else {
                    let v = recs[self.rng.below(recs.len() as u64) as usize].clone();
                    let Ty::Rec(i) = v.ty else { unreachable!() };
                    let (f, t) = self.rng.pick(&self.recs[i].fields.clone()).clone();
                    let e = self.expr(&t, d.min(2), sc);
                    let _ = writeln!(out, "{}.{f}={e}", v.name);
                }
            }
            10 => {
                // a match on an enum or option, binding fresh names
                if self.sums.is_empty() {
                    return;
                }
                let i = self.rng.below(self.sums.len() as u64) as usize;
                let t = self.rng.pick(&[Ty::Int, Ty::Str, Ty::Float]).clone();
                let n = self.fresh("v");
                let scrut = self.sum_expr(i, d.min(2), sc);
                let _ = writeln!(out, "let {n}=match ({scrut}){{");
                let variants = self.sums[i].variants.clone();
                let sname = self.sums[i].name.clone();
                for (v, fs) in variants {
                    let mut inner = sc.clone();
                    inner.can_return = false;
                    let pat = if fs.is_empty() {
                        format!("{sname}.{v}")
                    } else if fs[0].0.is_some() {
                        let binds: Vec<(String, Ty)> = fs.iter().map(|(gn, ft)| (self.fresh("p"), ft.clone())).collect();
                        let parts: Vec<String> = fs.iter().zip(&binds).map(|((gn, _), (b, _))| format!("{}:{b}", gn.as_ref().unwrap())).collect();
                        for (b, ft) in binds {
                            inner.vars.push(Var { name: b, ty: ft, mutable: false });
                        }
                        format!("{sname}.{v}{{{}}}", parts.join(","))
                    } else {
                        let binds: Vec<(String, Ty)> = fs.iter().map(|(_, ft)| (self.fresh("p"), ft.clone())).collect();
                        let parts: Vec<String> = binds.iter().map(|(b, _)| b.clone()).collect();
                        for (b, ft) in binds {
                            inner.vars.push(Var { name: b, ty: ft, mutable: false });
                        }
                        format!("{sname}.{v}({})", parts.join(","))
                    };
                    let e = self.expr(&t, d.min(2), &inner);
                    let _ = writeln!(out, "{pat}=>{e}");
                }
                let _ = writeln!(out, "}}");
                sc.vars.push(Var { name: n, ty: t, mutable: false });
            }
            11 => {
                // a closure value that captures, called later through expressions
                let n = self.fresh("k");
                let x = self.fresh("x");
                let body = self.int_body(&x, d, sc);
                let _ = writeln!(out, "let {n}=|{x}|{body}");
                sc.vars.push(Var { name: n, ty: Ty::Clo, mutable: false });
            }
            12 => {
                // an early return
                if sc.can_return {
                    let ret = self.current_ret();
                    let c = self.bool_expr(d.min(2), sc);
                    let e = self.expr(&ret, d.min(2), sc);
                    let _ = writeln!(out, "if {c}{{\nreturn {e}\n}}");
                }
            }
            13 => {
                // a for loop over a list with a conditional push
                let n = self.fresh("l");
                let x = self.fresh("x");
                let src = self.ints_expr(d.min(2), sc);
                let _ = writeln!(out, "var {n}:List[Int]=[]");
                let mut inner = sc.clone();
                inner.vars.push(Var { name: x.clone(), ty: Ty::Int, mutable: false });
                let c = self.bool_expr(1, &inner);
                let e = self.int_expr(d.min(2), &inner);
                let _ = writeln!(out, "for {x} in {src}{{\nif {c}{{\n{n}.push({e})\n}}\n}}");
                sc.vars.push(Var { name: n, ty: Ty::Ints, mutable: true });
            }
            14 => {
                // a match on an option
                let n = self.fresh("v");
                let o = self.opt_expr(d.min(2), sc);
                let q = self.fresh("q");
                let mut inner = sc.clone();
                inner.can_return = false;
                inner.vars.push(Var { name: q.clone(), ty: Ty::Int, mutable: false });
                let a = self.int_expr(d.min(2), &inner);
                let b = self.int_expr(d.min(2), sc);
                let _ = writeln!(out, "let {n}=match {o}{{\nsome({q})=>{a}\nnone=>{b}\n}}");
                sc.vars.push(Var { name: n, ty: Ty::Int, mutable: false });
            }
            _ => {
                // a string building loop over characters
                let n = self.fresh("s");
                let c = self.fresh("c");
                let src = self.str_expr(d.min(2), sc);
                let _ = writeln!(out, "var {n}=\"\"\nfor {c} in {src}.chars(){{\nif {c}.is_alpha(){{\n{n}+=\"{{{c}.upper()}}\"\n}}else{{\n{n}+=\"{{{c}.code()}}\"\n}}\n}}");
                sc.vars.push(Var { name: n, ty: Ty::Str, mutable: true });
            }
        }
    }

    fn current_ret(&self) -> Ty {
        self.cur_ret.clone().unwrap_or(Ty::Int)
    }
}

const TASKS: &str = r#"fn par_sum(xs:List[Int])->Int !async{
task.scope(|s|{
let hs=xs.chunks(2).map(|c|s.spawn(||c.sum()))
hs.map(|h|h.join()).sum()
})
}
fn par_pair(a:Int,b:Int)->Int !async{
task.scope(|s|{
let h1=s.spawn(||bnd(a*b))
let h2=s.spawn(||bnd(a+b))
h1.join()-h2.join()
})
}
"#;

/// The ways a program may end in a trap, as helper function and the call that traps.
const TRAPS: [(&str, &str, &str); 41] = [
    ("oob", "fn oob(i:Int)->Int{
let xs=[1,2,3]
xs[i]
}
", "oob(7)"),
    ("divz", "fn divz(a:Int,b:Int)->Int{
a/b
}
", "divz(5,bnd(0))"),
    ("unwrap", "fn unw(o:Opt[Int])->Int{
o.unwrap()
}
", "unw(none)"),
    ("overflow", "fn ovf(a:Int)->Int{
a+1
}
", "ovf(9223372036854775807)"),
    ("narrow", "fn nar(a:Int)->U8{
a.to[U8]()
}
", "nar(300)"),
    ("slice", "fn slc(s:Str,n:Int)->Str{
s[0..n]
}
", "slc(\"abc\",9)"),
    ("assert", "fn asr(a:Int){
assert a==2
}
", "asr(1)"),
    ("pow", "fn pw(a:Int)->Int{
pow(2,a)
}
", "pw(-1)"),
    // 6.3b2: one program per kind of trap that names values or a type; every backend must say the same words.
    ("oob-neg", "fn oobn(i:Int)->Int{
let xs=[1,2,3]
xs[i]
}
", "oobn(-4)"),
    ("set", "fn st(i:Int)->Int{
var xs=[1,2,3]
xs[i]=9
xs[0]
}
", "st(bnd(5))"),
    ("insert", "fn ins(i:Int)->Int{
var xs=[1,2,3]
xs.insert(i,9)
xs[0]
}
", "ins(bnd(6))"),
    ("remove", "fn rem(i:Int)->Int{
var xs=[1,2,3]
xs.remove(i)
}
", "rem(bnd(3))"),
    ("list-slice", "fn lsl(n:Int)->Int{
let xs=[1,2,3]
xs[1..n].len()
}
", "lsl(bnd(8))"),
    ("list-slice-back", "fn lsb(a:Int,b:Int)->Int{
let xs=[1,2,3]
xs[a..b].len()
}
", "lsb(2,bnd(1))"),
    ("str-slice-wide", "fn ssw(n:Int)->Str{
let s=\"é日本\"
s[1..n]
}
", "ssw(bnd(9))"),
    ("bytes-slice", "fn bsl(n:Int)->Int{
let b=\"abc\".to_bytes()
b.slice(0,n).len()
}
", "bsl(bnd(9))"),
    ("byte-at", "fn bat(n:Int)->Int{
\"abc\".byte_at(n)
}
", "bat(bnd(5))"),
    ("buf-get", "fn bg(n:Int)->Int{
let b:Buf[U32]=Buf.new(4)
b[n].to[Int]()
}
", "bg(bnd(4))"),
    ("buf-set", "fn bs(n:Int)->Int{
var b:Buf[U16]=Buf.new(4)
b[n]=1
b[0].to[Int]()
}
", "bs(bnd(-1))"),
    ("buf-copy", "fn bc(n:Int)->Int{
var b:Buf[U8]=Buf.new(4)
let c:Buf[U8]=Buf.new(8)
b.copy_from(n,c,0,3)
b[0].to[Int]()
}
", "bc(bnd(2))"),
    ("shl", "fn shl(a:Int,b:Int)->Int{
a<<b
}
", "shl(1,bnd(70))"),
    ("shr-neg", "fn shn(a:Int,b:Int)->Int{
a>>b
}
", "shn(1,bnd(-1))"),
    ("shl-i32", "fn shi(a:Int,b:Int)->Int{
let x:I32=a.to[I32]()
let y:I32=b.to[I32]()
(x<<y).to[Int]()
}
", "shi(1,bnd(40))"),
    ("overflow-i32", "fn oi(a:Int)->Int{
let x:I32=a.to[I32]()
(x+x).to[Int]()
}
", "oi(2000000000)"),
    ("overflow-mul", "fn om(a:Int)->Int{
a*a
}
", "om(5000000000)"),
    ("overflow-u8", "fn ou(a:Int)->Int{
let x:U8=a.to[U8]()
(x-x-1).to[Int]()
}
", "ou(bnd(1))"),
    ("overflow-neg", "fn on(a:Int)->Int{
-a
}
", "on(-9223372036854775807-1)"),
    ("overflow-u64", "fn o6(a:Int)->Int{
let x:U64=a.to[U64]()
(x*x).to[Int]()
}
", "o6(4294967296)"),
    ("convert-i32", "fn ci(a:Int)->I32{
a.to[I32]()
}
", "ci(3000000000)"),
    ("convert-neg", "fn cn(a:Int)->U64{
a.to[U64]()
}
", "cn(bnd(-1))"),
    ("convert-u64", "fn cu(a:Int)->Int{
let x:U64=a.to[U64]()*4
x.to[Int]()
}
", "cu(3000000000000000000)"),
    ("convert-float", "fn cf(a:Float)->Int{
a.to[Int]()
}
", "cf(1000000000000000000000000000000.0)"),
    ("unwrap-err", "fn une(r:Res[Int,Str])->Int{
r.unwrap()
}
", "une(err(\"bad\"))"),
    ("assert-msg", "fn asm(a:Int)->Int{
assert a==2,\"not two\"
a
}
", "asm(bnd(1))"),
    ("panic", "fn pan(a:Int)->Int{
panic(\"went wrong at {a}\")
}
", "pan(bnd(3))"),
    ("array-oob", "fn aoo(i:Int)->Int{
let a:Array[Int,3]=[1,2,3]
a[i]
}
", "aoo(bnd(7))"),
    ("array-oob-neg", "fn aon(i:Int)->Int{
let a:Array[Int,3]=[1,2,3]
a[i]
}
", "aon(bnd(0)-4)"),
    ("array-set", "fn aso(i:Int)->Int{
var a:Array[Int,3]=[1,2,3]
a[i]=9
a[0]
}
", "aso(bnd(5))"),
    ("str-index", "fn six(i:Int)->Char{
let s=\"h\\u{e9}y\"
s[i]
}
", "six(bnd(9))"),
    ("str-index-neg", "fn sxn(i:Int)->Char{
let s=\"h\\u{e9}y\"
s[i]
}
", "sxn(bnd(0)-1)"),
    ("assert-interp", "fn asi(a:Int)->Int{
assert a==2,\"not two but {a}\"
a
}
", "asi(bnd(1))"),
];

pub fn generate(seed: u64) -> Program {
    let mut g = Gen::new(seed);
    let mut out = String::from("use std.task
");
    g.gen_types(&mut out);
    out.push_str(PRELUDE);
    let with_tasks = g.chance(1, 2);
    if with_tasks {
        out.push_str(TASKS);
        g.fns.push(FnDef { name: "par_sum".into(), params: vec![Ty::Ints], ret: Ty::Int });
        g.fns.push(FnDef { name: "par_pair".into(), params: vec![Ty::Int, Ty::Int], ret: Ty::Int });
    }
    let first = g.fns.len();
    let n = g.rng.range(5, 9);
    for i in 0..n {
        let name = format!("f{i}");
        let np = g.rng.range(0, 3);
        let mut sc = Scope { vars: vec![], can_return: true };
        let mut params = vec![];
        let mut ptext = vec![];
        for _ in 0..np {
            let t = g.any_ty();
            let pn = g.fresh("p");
            ptext.push(format!("{pn}:{}", t.text(&g)));
            sc.vars.push(Var { name: pn, ty: t.clone(), mutable: false });
            params.push(t);
        }
        let ret = g.value_ty();
        g.cur_ret = Some(ret.clone());
        let mut body = String::new();
        let stmts = g.rng.range(1, 4) as u64;
        g.block(&ret, &mut sc, 3, stmts, &mut body);
        let _ = writeln!(out, "fn {name}({})->{}{{
{body}}}", ptext.join(","), ret.text(&g));
        g.fns.push(FnDef { name, params, ret });
    }
    let (helper, call, kind) = if g.chance(1, 5) {
        let (kind, helper, call) = *g.rng.pick(&TRAPS);
        (Some(helper), Some(call), Some(kind))
    } else {
        (None, None, None)
    };
    if let Some(h) = helper {
        out.push_str(h);
    }
    out.push_str("fn main(){
");
    let sc = Scope::default();
    for i in first..g.fns.len() {
        let f = FnDef { name: g.fns[i].name.clone(), params: g.fns[i].params.clone(), ret: g.fns[i].ret.clone() };
        let args: Vec<String> = f.params.iter().map(|p| g.expr(p, 2, &sc)).collect();
        let call = format!("{}({})", f.name, args.join(","));
        if f.ret == Ty::Clo {
            let _ = writeln!(out, "print({call}({}))", g.lit_int());
        } else if f.ret == Ty::OptInt {
            let _ = writeln!(out, "print({call}.show())");
        } else {
            let _ = writeln!(out, "print({call})");
        }
    }
    let mut expect = Expect::Finishes;
    if let (Some(c), Some(k)) = (call, kind) {
        let _ = writeln!(out, "print(\"before the trap\")
print({c})");
        expect = Expect::Traps(k);
    }
    out.push_str("}
");
    Program { source: out, expect }
}

/// One program per kind of trap (the table above): `(kind, source)`; each prints a line, then traps.
pub fn trap_programs() -> Vec<(&'static str, String)> {
    TRAPS.iter().map(|(kind, helper, call)| (*kind, format!("fn bnd(x:Int)->Int{{\nx%1000003\n}}\n{helper}fn main(){{\nprint(\"before the trap\")\nprint({call})\n}}\n"))).collect()
}
