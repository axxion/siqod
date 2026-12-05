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

use std::collections::BTreeSet;
use std::fmt::Write;

/// Every construct a generated program may use, as the generator names it when it makes one (`Gen::mark`): the
/// measure of what the differential test (`diff.rs`) compares. A construct that no seed of the coverage test makes, or
/// a name that is not here, fails `diff.rs`; a new kind of statement or expression adds its name.
pub const FEATURES: &[&str] = &[
    // types
    "int", "int-wide", "float", "bool", "str", "list", "opt", "tuple", "record", "enum", "closure", "map", "set", "res", "array",
    // statements and control flow
    "for-range", "range-incl", "for-list", "while", "loop", "break", "continue", "early-return", "assign-cond", "str-chars-loop", "defer",
    "mut-param", "tuple-let", "tuple-for", "tuple-assign", "map-counter", "field-update", "trap",
    // patterns
    "match-enum", "match-opt", "match-int-lit", "match-str-lit", "match-guard", "res-match",
    // items
    "generic-enum", "trait-impl-struct", "or-pattern", "method", "method-mut-self", "generic-fn", "generic-bound", "generic-struct", "trait-default", "dyn", "const", "comptime", "comptime-reflect",
    "derive-json",
    // closures and expressions
    "closure-capture", "closure-block", "underscore-closure", "if-expr", "power-op", "char", "radix", "float-fixed", "lines",
    // collections
    "map-get", "map-len", "map-keys", "map-eq", "map-show", "set-insert", "set-str", "set-tuple", "set-len", "set-contains", "set-eq",
    "set-to-list", "set-show", "array-index", "array-assign", "array-eq", "array-show", "ordmap", "bytes", "buf", "buf-fill",
    // Opt and Res
    "res-combinators", "res-show", "question-res", "question-opt", "question-convert", "opt-combinators",
    // tasks
    "task-scope", "spawn", "shared", "shared-modify", "atomic", "channel", "channel-bounded", "select", "par-methods",
    // library
    "json", "json-value", "regex", "simd-i32x4", "simd-i64x2", "simd-f64x2", "simd-f32x4", "simd-u8x16",
];

/// What the generator does not make, and why: the item that counts it (`docs/tasks.md` 6.3b4).
pub const NOT_GENERATED: &[(&str, &str)] = &[];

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
    /// `Map[Int, Int]` (6.3b4: it has had `Show` since 5.12b, so it is a type like the others).
    Map,
    /// `Set[Int]`.
    Set,
    /// `Res[Int, Str]`.
    Res,
    /// `Array[Int, 3]`.
    Arr,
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
            Ty::Map => "Map[Int,Int]".into(),
            Ty::Set => "Set[Int]".into(),
            Ty::Res => "Res[Int,Str]".into(),
            Ty::Arr => "Array[Int,3]".into(),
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
    /// What the program uses (`FEATURES`), filled where the text is made.
    feats: BTreeSet<&'static str>,
    /// Top-level `const`s of `comptime` values (all `Int`).
    consts: Vec<String>,
    /// SIMD vectors are refused by `--target wasm` (E0218), so only some programs use them.
    simd: bool,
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
    /// The constructs of `FEATURES` the program uses.
    pub features: BTreeSet<&'static str>,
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
fn twice_k(self,k:Int)->Self{
self.scale(k).scale(k)
}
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
trait Wt{
fn wt(self,k:Int)->Int
fn bump(mut self,k:Int)
fn twice_wt(self,k:Int)->Int{
bnd(self.wt(k)*2)
}
}
struct WA{
v:Int
}
struct WB{
v:Int
w:Str
}
impl Wt for WA{
fn wt(self,k:Int)->Int{
bnd(self.v+k)
}
fn bump(mut self,k:Int){
self.v=bnd(self.v+k)
}
}
impl Wt for WB{
fn wt(self,k:Int)->Int{
bnd(self.v*2+self.w.len()+k)
}
fn bump(mut self,k:Int){
self.v=bnd(self.v-k)
self.w=self.w.repeat(abs(k)%3)
}
fn twice_wt(self,k:Int)->Int{
bnd(self.v+k)
}
}
fn dyn_mix(xs:List[Int],k:Int)->Int{
var ws:List[dyn Wt]=[]
for x in xs{
if x%2==0{
ws.push(WA{v:x}.to[dyn Wt]())
}else{
ws.push(WB{v:x,w:"ab"}.to[dyn Wt]())
}
}
var t=0
var i=0
while i<ws.len(){
ws[i].bump(k)
t=bnd(t+ws[i].wt(k)+ws[i].twice_wt(1))
i+=1
}
t
}
@derive(Eq,Show)
struct Box[T]{
v:T
}
@derive(Eq,Show)
enum Tree[T]{
Leaf
Node(T,Int)
}
fn ct(n:Int)->Int{
var a=1
var i=0
while i<n{
a=bnd(a*3+i)
i+=1
}
a
}
fn arr3(a:Int,b:Int,c:Int)->Array[Int,3]{
let r:Array[Int,3]=[a,b,c]
r
}
fn addto(mut xs:List[Int],v:Int){
xs.push(v)
}
fn bumpn(mut n:Int,k:Int){
n=bnd(n+k)
}
fn setof(xs:List[Int])->Set[Int]{
var s:Set[Int]=Set.new()
for x in xs{
s.insert(x)
}
s
}
fn mapof(xs:List[Int])->Map[Int,Int]{
var m:Map[Int,Int]=Map.new()
for x in xs{
m[abs(x)%5]+=x
}
m
}
fn byat(b:Bytes,i:Int)->Int{
if b.len()==0{
0
}else{
b[abs(i)%b.len()]
}
}
fn rx(p:Str)->regex.Regex{
regex.compile(p).unwrap()
}
fn jp(t:Str)->Str{
match json.parse(t){
ok(v)=>json.print(v)
err(e)=>e.show()
}
}
fn rok(n:Int)->Res[Int,Str]{
ok(n)
}
fn rerr(m:Str)->Res[Int,Str]{
err(m)
}
fn rpos(v:Int)->Res[Int,Str]{
if v>=0{
ok(v)
}else{
err("neg {v}")
}
}
fn rparse(s:Str)->Res[Int,Str]{
let n=s.parse_int().ok_or("bad {s}")?
ok(n)
}
fn rdiv(a:Int,b:Int)->Res[Int,Str]{
if b==0{
return err("div0")
}
ok(a/b)
}
fn rsum(a:Str,b:Str)->Res[Int,Str]{
let x=rparse(a)?
let y=rparse(b)?
ok(bnd(x+y))
}
"#;

impl Gen {
    pub fn new(seed: u64) -> Gen {
        Gen { rng: Rng::new(seed), counter: 0, recs: vec![], sums: vec![], fns: vec![], cur_ret: None, nodes: 0, feats: BTreeSet::new(), consts: vec![], simd: false }
    }

    fn fresh(&mut self, base: &str) -> String {
        self.counter += 1;
        format!("{base}{}", self.counter)
    }

    fn chance(&mut self, num: u64, den: u64) -> bool {
        self.rng.chance(num, den)
    }

    /// Records that the program uses the construct `f` (it must be in `FEATURES`).
    fn mark(&mut self, f: &'static str) {
        self.feats.insert(f);
    }

    // ------------------------------------------------------------------ types
    fn field_ty(&mut self) -> Ty {
        self.rng.pick(&[Ty::Int, Ty::Int, Ty::Float, Ty::Str, Ty::Bool, Ty::Ints, Ty::OptInt]).clone()
    }

    fn any_ty(&mut self) -> Ty {
        let mut pool = vec![Ty::Int, Ty::Int, Ty::Float, Ty::Bool, Ty::Str, Ty::Ints, Ty::Strs, Ty::Floats, Ty::OptInt, Ty::Pair, Ty::Clo];
        pool.push(Ty::Wide(*self.rng.pick(&WIDTHS)));
        pool.extend([Ty::Map, Ty::Set, Ty::Res, Ty::Arr]);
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
            let _ = writeln!(out, "@derive(Eq,Show,Json,Clone)\nstruct {}{{", r.name);
            for (n, t) in &r.fields {
                let _ = writeln!(out, "{n}:{}", t.text(self));
            }
            let _ = writeln!(out, "}}");
            // methods: one reads every field, one changes the first (`mut self`), one lists them at compile time
            let mut terms = vec![];
            for (n, t) in &r.fields {
                terms.push(match t {
                    Ty::Int => format!("self.{n}"),
                    Ty::Float => format!("clampf(self.{n}).to[Int]()"),
                    Ty::Bool => format!("(if self.{n}{{1}}else{{0}})"),
                    Ty::Str | Ty::Ints => format!("self.{n}.len()"),
                    _ => format!("self.{n}.unwrap_or(0)"),
                });
            }
            let (n0, t0) = &r.fields[0];
            let change = match t0 {
                Ty::Int => format!("self.{n0}=bnd(self.{n0}+k)"),
                Ty::Float => format!("self.{n0}=clampf(self.{n0}+k.to[Float]())"),
                Ty::Bool => format!("self.{n0}=not self.{n0}"),
                Ty::Str => format!("self.{n0}=self.{n0}+\"{{k}}\""),
                Ty::Ints => format!("self.{n0}.push(k)"),
                _ => format!("self.{n0}=some(k)"),
            };
            let _ = writeln!(
                out,
                "impl {0}{{\nfn mscore(self)->Int{{\nbnd({1})\n}}\nfn bump(mut self,k:Int){{\n{change}\n}}\nfn desc(self)->Str{{\nvar s=\"\"\ncomptime for f in type_info[{0}].fields{{\ns+=\"{{f.name}}={{f.get(self)}};\"\n}}\ns\n}}\n}}",
                r.name,
                terms.join("+")
            );
        }
        for s in &self.sums {
            let _ = writeln!(out, "@derive(Eq,Show,Json,Clone)\nenum {}{{", s.name);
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
        // (`Map`, `Set`, `Res` and `Arr` mark themselves.)
        if let Some(f) = match t {
            Ty::Int => Some("int"),
            Ty::Float => Some("float"),
            Ty::Bool => Some("bool"),
            Ty::Str => Some("str"),
            Ty::Ints | Ty::Strs | Ty::Floats => Some("list"),
            Ty::OptInt => Some("opt"),
            Ty::Pair => Some("tuple"),
            Ty::Rec(_) => Some("record"),
            Ty::Sum(_) => Some("enum"),
            Ty::Wide(_) => Some("int-wide"),
            Ty::Clo => Some("closure"),
            Ty::Map | Ty::Set | Ty::Res | Ty::Arr => None,
        } {
            self.mark(f);
        }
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
            Ty::Map => self.map_expr(d, sc),
            Ty::Set => self.set_expr(d, sc),
            Ty::Res => self.res_expr(d, sc),
            Ty::Arr => self.arr_expr(d, sc),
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
            return Some(if self.chance(1, 2) {
                self.mark("if-expr");
                format!("(if {c}{{{a}}}else{{{b}}})")
            } else {
                self.mark("generic-fn");
                format!("pick({c},{a},{b})")
            });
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
        match self.rng.below(34) {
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
            23 => {
                self.mark("generic-bound");
                format!("twice({},{})", self.int_expr(d - 1, sc), self.int_expr(d - 1, sc))
            }
            _ => self.extra_int(d, sc),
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
        if self.simd && self.chance(1, 8) {
            return self.simd_float(d - 1, sc);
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
        match self.rng.below(18) {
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
            14..=17 => self.extra_bool(d, sc),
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
        match self.rng.below(26) {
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
            17 => self.field_access(&Ty::Str, d, sc).unwrap_or_else(|| self.lit_str()),
            _ => self.extra_str(d, sc),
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
        match self.rng.below(28) {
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
            19 => self.field_access(&Ty::Ints, d, sc).unwrap_or_else(|| "[1,2,3]".to_string()),
            _ => self.extra_ints(d, sc),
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
        if d > 0 && self.chance(1, 6) {
            self.mark("trait-impl-struct");
            self.mark("generic-bound");
            return format!("twice({},{})", self.rec_expr(i, d - 1, sc), self.int_expr(d - 1, sc));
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
        let mut k = self.rng.below(36);
        if sc.can_return && matches!(self.current_ret(), Ty::Res | Ty::OptInt) && self.chance(1, 5) {
            // a function that returns a `Res` or an `Opt` often uses `?`
            k = 16 + 1;
        }
        if k >= 16 {
            return self.stmt_new(k - 16, sc, d, out);
        }
        match k {
            0..=3 => {
                let t = self.value_ty();
                let n = self.fresh("v");
                let e = self.expr(&t, d, sc);
                let _ = writeln!(out, "let {n}={e}");
                sc.vars.push(Var { name: n, ty: t, mutable: false });
            }
            4 | 5 => {
                // an accumulator over a counted loop
                self.mark("for-range");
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
                self.mark("while");
                let n = self.fresh("w");
                let c = self.fresh("c");
                let k = self.rng.range(1, 6);
                let _ = writeln!(out, "var {n}=0\nvar {c}=0\nwhile {c}<{k}{{");
                let mut inner = sc.clone();
                inner.vars.push(Var { name: c.clone(), ty: Ty::Int, mutable: false });
                let e = self.int_expr(d.min(2), &inner);
                let _ = writeln!(out, "{n}=bnd({n}+{e})");
                if self.chance(1, 3) {
                    self.mark("break");
                    let cond = self.bool_expr(1, &inner);
                    let _ = writeln!(out, "if {cond}{{\nbreak\n}}");
                }
                if self.chance(1, 4) {
                    self.mark("continue");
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
                self.mark("assign-cond");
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
                self.mark("map-counter");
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
                self.mark("field-update");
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
                self.mark("match-enum");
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
                        let binds: Vec<(String, Ty)> = fs.iter().map(|(_, ft)| (self.fresh("p"), ft.clone())).collect();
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
                self.mark("closure-capture");
                let n = self.fresh("k");
                let x = self.fresh("x");
                let body = self.int_body(&x, d, sc);
                let _ = writeln!(out, "let {n}=|{x}|{body}");
                sc.vars.push(Var { name: n, ty: Ty::Clo, mutable: false });
            }
            12 => {
                // an early return
                if sc.can_return {
                    self.mark("early-return");
                    let ret = self.current_ret();
                    let c = self.bool_expr(d.min(2), sc);
                    let e = self.expr(&ret, d.min(2), sc);
                    let _ = writeln!(out, "if {c}{{\nreturn {e}\n}}");
                }
            }
            13 => {
                // a for loop over a list with a conditional push
                self.mark("for-list");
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
                self.mark("match-opt");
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
                self.mark("str-chars-loop");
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

/// The constructs of 6.3b4 (the types of `docs/design.md` §2 that have no syntax of their own, `Set`, `Res` with `?`,
/// `Shared`/`Atomic`, channels and `select`, `comptime`, SIMD, `Buf`, `std.json` and `std.regex`) and the control and
/// pattern forms of `spec/core.md` that nothing used before: the parts of the generator that make them.
impl Gen {
    // ------------------------------------------------------------------ the new types
    fn set_expr(&mut self, d: u32, sc: &Scope) -> String {
        if let Some(e) = self.common(&Ty::Set, d, sc) {
            return e;
        }
        self.mark("set");
        if d == 0 {
            return format!("setof({})", if self.chance(1, 3) { "[]".to_string() } else { "[3,1,3]".to_string() });
        }
        match self.rng.below(3) {
            0 => format!("setof({})", self.ints_expr(d - 1, sc)),
            1 => {
                let x = self.fresh("x");
                format!("setof({}.map(|{x}|abs({x})%9))", self.ints_expr(d - 1, sc))
            }
            _ => format!("setof({}+{})", self.ints_expr(d - 1, sc), self.ints_expr(d - 1, sc)),
        }
    }

    fn map_expr(&mut self, d: u32, sc: &Scope) -> String {
        if let Some(e) = self.common(&Ty::Map, d, sc) {
            return e;
        }
        self.mark("map");
        if d == 0 {
            return "mapof([4,9,4])".to_string();
        }
        format!("mapof({})", self.ints_expr(d - 1, sc))
    }

    fn arr_expr(&mut self, d: u32, sc: &Scope) -> String {
        if let Some(e) = self.common(&Ty::Arr, d, sc) {
            return e;
        }
        self.mark("array");
        let (a, b, c) = if d == 0 { (self.lit_int(), self.lit_int(), self.lit_int()) } else { (self.int_expr(d - 1, sc), self.int_expr(d - 1, sc), self.int_expr(d - 1, sc)) };
        format!("arr3({a},{b},{c})")
    }

    fn res_expr(&mut self, d: u32, sc: &Scope) -> String {
        if let Some(e) = self.common(&Ty::Res, d, sc) {
            return e;
        }
        self.mark("res");
        if d == 0 {
            return if self.chance(1, 2) { format!("rok({})", self.lit_int()) } else { format!("rerr({})", self.lit_str()) };
        }
        match self.rng.below(10) {
            0 | 1 => format!("rok({})", self.int_expr(d - 1, sc)),
            2 => format!("rerr({})", self.str_expr(d - 1, sc)),
            3 => format!("rparse({})", self.str_expr(d - 1, sc)),
            4 => format!("rdiv({},{})", self.int_expr(d - 1, sc), self.int_expr(d - 1, sc)),
            5 => format!("rsum({},{})", self.str_expr(d - 1, sc), self.str_expr(d - 1, sc)),
            6 => {
                let x = self.fresh("x");
                self.mark("res-combinators");
                format!("{}.map(|{x}|bnd({x}+{}))", self.res_expr(d - 1, sc), self.lit_int())
            }
            7 => {
                let x = self.fresh("x");
                self.mark("res-combinators");
                format!("{}.map_err(|{x}|{x}+\"!\")", self.res_expr(d - 1, sc))
            }
            8 => {
                let x = self.fresh("x");
                self.mark("res-combinators");
                format!("{}.and_then(|{x}|rpos({x}-{}))", self.res_expr(d - 1, sc), self.lit_int())
            }
            _ => {
                self.mark("res-combinators");
                format!("{}.ok_or(\"none\")", self.opt_expr(d - 1, sc))
            }
        }
    }

    // ------------------------------------------------------------------ expressions of the new kinds
    /// An `Int` made by one of the new constructs.
    fn extra_int(&mut self, d: u32, sc: &Scope) -> String {
        if self.simd && self.chance(1, 4) {
            return self.simd_int(d - 1, sc);
        }
        match self.rng.below(25) {
            0 => {
                self.mark("set-len");
                format!("{}.len()", self.set_expr(d - 1, sc))
            }
            1 => {
                self.mark("map-len");
                format!("{}.len()", self.map_expr(d - 1, sc))
            }
            2 => {
                self.mark("map-get");
                format!("{}.get(abs({})%5).unwrap_or(-1)", self.map_expr(d - 1, sc), self.int_expr(d - 1, sc))
            }
            3 | 4 => {
                self.mark("array-index");
                format!("{}[abs({})%3]", self.arr_expr(d - 1, sc), self.int_expr(d - 1, sc))
            }
            5 => format!("{}.unwrap_or({})", self.res_expr(d - 1, sc), self.int_expr(d - 1, sc)),
            6 => {
                self.mark("bytes");
                format!("byat({}.to_bytes(),{})", self.str_expr(d - 1, sc), self.int_expr(d - 1, sc))
            }
            7 => {
                self.mark("comptime");
                format!("(comptime ct({}))", self.rng.range(0, 30))
            }
            8 => {
                if self.consts.is_empty() {
                    return self.lit_int();
                }
                self.mark("const");
                let i = self.rng.below(self.consts.len() as u64) as usize;
                self.consts[i].clone()
            }
            9 => {
                if self.simd {
                    return self.simd_int(d - 1, sc);
                }
                self.regex_int(d - 1, sc)
            }
            10 | 11 => self.regex_int(d - 1, sc),
            12 => {
                self.mark("json");
                let t = self.str_expr(d - 1, sc);
                format!("jp({t}).len()")
            }
            13 => {
                let recs: Vec<(String, usize)> = sc.vars.iter().filter_map(|v| if let Ty::Rec(i) = v.ty { Some((v.name.clone(), i)) } else { None }).collect();
                if recs.is_empty() {
                    return self.lit_int();
                }
                self.mark("method");
                let (n, _) = recs[self.rng.below(recs.len() as u64) as usize].clone();
                format!("{n}.mscore()")
            }
            14 => {
                self.mark("underscore-closure");
                format!("{}.map(_*2).fold(0,_+_)", self.ints_expr(d - 1, sc))
            }
            15 => {
                self.mark("char");
                format!("Char.from_code(65+abs({})%26).code()", self.int_expr(d - 1, sc))
            }
            16 => {
                self.mark("power-op");
                format!("((abs({})%100)**2)", self.int_expr(d - 1, sc))
            }
            17 => {
                self.mark("generic-struct");
                format!("Box{{v:{}}}.v", self.int_expr(d - 1, sc))
            }
            18 => {
                self.mark("trait-default");
                format!("{}.twice_k({})", self.int_expr(d - 1, sc), self.int_expr(d - 1, sc))
            }
            19 => {
                self.mark("par-methods");
                match self.rng.below(3) {
                    0 => format!("{}.par_map(_*3).sum()", self.ints_expr(d - 1, sc)),
                    1 => format!("{}.par_filter(_>2).len()", self.ints_expr(d - 1, sc)),
                    _ => format!("{}.par_reduce(0,_+_)", self.ints_expr(d - 1, sc)),
                }
            }
            20 => {
                self.mark("lines");
                format!("{}.lines().len()", self.str_expr(d - 1, sc))
            }
            21 => {
                self.mark("array-index");
                let a = self.arr_expr(d - 1, sc);
                format!("{a}.to_list().sum()")
            }
            22 => {
                self.mark("opt-combinators");
                format!("{}.map_or(-1,|q|bnd(q*2))", self.opt_expr(d - 1, sc))
            }
            23 => {
                self.mark("dyn");
                format!("dyn_mix({},{})", self.ints_expr(d - 1, sc), self.int_expr(d - 1, sc))
            }
            _ => {
                self.mark("opt-combinators");
                format!("{}.and_then(|q|if q>0{{some(q-1)}}else{{no()}}).unwrap_or(0)", self.opt_expr(d - 1, sc))
            }
        }
    }

    fn extra_bool(&mut self, d: u32, sc: &Scope) -> String {
        match self.rng.below(10) {
            0 => {
                self.mark("set-contains");
                format!("{}.contains(abs({})%9)", self.set_expr(d - 1, sc), self.int_expr(d - 1, sc))
            }
            1 => {
                self.mark("set-eq");
                format!("({}=={})", self.set_expr(d - 1, sc), self.set_expr(d - 1, sc))
            }
            2 => {
                self.mark("map-eq");
                format!("({}=={})", self.map_expr(d - 1, sc), self.map_expr(d - 1, sc))
            }
            3 => {
                self.mark("array-eq");
                format!("({}=={})", self.arr_expr(d - 1, sc), self.arr_expr(d - 1, sc))
            }
            4 => {
                let f = if self.chance(1, 2) { "is_ok" } else { "is_err" };
                format!("{}.{f}()", self.res_expr(d - 1, sc))
            }
            5 | 6 => {
                self.mark("regex");
                format!("{}.matches({})", self.rx_pat(), self.str_expr(d - 1, sc))
            }
            7 => {
                self.mark("json");
                let t = self.str_expr(d - 1, sc);
                format!("json.parse({t}).is_ok()")
            }
            8 => {
                self.mark("char");
                format!("Char.from_code(60+abs({})%60).is_upper()", self.int_expr(d - 1, sc))
            }
            _ => {
                self.mark("opt-combinators");
                format!("{}.is_some_and(|q|q>{})", self.opt_expr(d - 1, sc), self.lit_int())
            }
        }
    }

    fn extra_str(&mut self, d: u32, sc: &Scope) -> String {
        match self.rng.below(14) {
            0 => {
                self.mark("res-show");
                format!("{}.show()", self.res_expr(d - 1, sc))
            }
            1 => {
                self.mark("set-show");
                format!("\"{{{}.to_list()}}\"", self.set_expr(d - 1, sc))
            }
            2 => {
                self.mark("regex");
                format!("{}.replace({},\"<$0>\")", self.rx_pat(), self.str_expr(d - 1, sc))
            }
            3 => {
                self.mark("regex");
                format!("{}.split({}).join(\"|\")", self.rx_pat(), self.str_expr(d - 1, sc))
            }
            4 => {
                self.mark("regex");
                format!("{}.find({}).map(|m|m.text).unwrap_or(\"-\")", self.rx_pat(), self.str_expr(d - 1, sc))
            }
            5 | 6 => {
                self.mark("json");
                if self.chance(1, 3) {
                    format!("jp({})", self.str_expr(d - 1, sc))
                } else {
                    format!("jp({})", self.json_text())
                }
            }
            7 => {
                self.mark("float-fixed");
                format!("{}.fixed(abs({})%4)", self.float_expr(d - 1, sc), self.int_expr(d - 1, sc))
            }
            8 => {
                self.mark("radix");
                let f = if self.chance(1, 2) { "bin()".to_string() } else { format!("radix(2+abs({})%35)", self.int_expr(d - 1, sc)) };
                format!("abs({}).{f}", self.int_expr(d - 1, sc))
            }
            9 => {
                self.mark("char");
                "'z'.to_str()".to_string()
            }
            10 => {
                let recs: Vec<String> = sc.vars.iter().filter(|v| matches!(v.ty, Ty::Rec(_))).map(|v| v.name.clone()).collect();
                if recs.is_empty() {
                    return self.lit_str();
                }
                self.mark("comptime-reflect");
                format!("{}.desc()", recs[self.rng.below(recs.len() as u64) as usize])
            }
            11 => {
                self.mark("map-show");
                format!("\"{{{}.keys()}}\"", self.map_expr(d - 1, sc))
            }
            12 => {
                self.mark("array-show");
                format!("\"{{{}.to_list()}}\"", self.arr_expr(d - 1, sc))
            }
            _ => {
                self.mark("opt-combinators");
                format!("{}.map(|q|\"v{{q}}\").unwrap_or_default()", self.opt_expr(d - 1, sc))
            }
        }
    }

    fn extra_ints(&mut self, d: u32, sc: &Scope) -> String {
        match self.rng.below(8) {
            0 => {
                self.mark("set-to-list");
                format!("{}.to_list()", self.set_expr(d - 1, sc))
            }
            1 => {
                self.mark("map-keys");
                format!("{}.keys()", self.map_expr(d - 1, sc))
            }
            2 => {
                self.mark("map-keys");
                format!("{}.values()", self.map_expr(d - 1, sc))
            }
            3 => {
                self.mark("array-index");
                format!("{}.to_list()", self.arr_expr(d - 1, sc))
            }
            4 => {
                self.mark("range-incl");
                format!("(0..=abs({})%6)", self.int_expr(d - 1, sc))
            }
            5 => {
                self.mark("underscore-closure");
                format!("{}.map(_*2)", self.ints_expr(d - 1, sc))
            }
            6 => {
                self.mark("underscore-closure");
                format!("{}.filter(_>1)", self.ints_expr(d - 1, sc))
            }
            _ => {
                self.mark("regex");
                format!("{}.find_all({}).map(|m|m.start)", self.rx_pat(), self.str_expr(d - 1, sc))
            }
        }
    }

    /// A regular expression of the pool, as the text of a call that makes it.
    fn rx_pat(&mut self) -> String {
        const POOL: [&str; 16] = [
            r#""[a-c]+""#, r#""(a+)(b*)""#, r#""^a""#, r#""a$""#, r#""\\w+""#, r#""\\d+""#, r#""[^,]+""#, r#""x?y+""#, r#""(ab|xy)+""#, r#"".""#,
            r#""é.""#, r#""[é日]""#, r#""\\s*,\\s*""#, r#""o\{1,2}""#, r#""(?:ab)*c""#, r#""\\bone\\b""#,
        ];
        let p = *self.rng.pick(&POOL);
        format!("rx({p})")
    }

    /// The text of a JSON value, or of something that is not one, as a Siqod string literal.
    fn json_text(&mut self) -> String {
        const POOL: [&str; 14] = [
            r#""[1, 2.5, \"x\", null, true]""#,
            r#""\{\"a\": [1, \{\"b\": null}], \"c\": \"d\\u00e9\"}""#,
            r#""  [ ]  ""#,
            r#""[1e3, -0.0, 123456789012345678901, 0.1, 1E-2]""#,
            r#""\"\\ud83d\\ude00 é日本\"""#,
            r#""[1,""#,
            r#""\{\"a\" 1}""#,
            r#""tru""#,
            r#""\"abc""#,
            r#""01""#,
            r#""1e""#,
            r#""[[[[[[1]]]]]]""#,
            r#""\{\"k\": 18446744073709551616, \"m\": -9223372036854775808}""#,
            r#""[1,2,]""#,
        ];
        self.rng.pick(&POOL).to_string()
    }

    fn regex_int(&mut self, d: u32, sc: &Scope) -> String {
        self.mark("regex");
        match self.rng.below(3) {
            0 => format!("{}.find_all({}).len()", self.rx_pat(), self.str_expr(d, sc)),
            1 => format!("{}.find({}).map(|m|m.start*100+m.end).unwrap_or(-1)", self.rx_pat(), self.str_expr(d, sc)),
            _ => format!("{}.split({}).len()", self.rx_pat(), self.str_expr(d, sc)),
        }
    }

    /// An `Int` with no calls in it: a SIMD vector that is alive while a function that may wait (`par_sum`, a task) runs
    /// cannot be kept by the state machine of the caller, and natively that is refused (`E0481`, 6.3b4b), so the lanes of
    /// a vector are made of literals, variables and arithmetic only.
    fn pure_int(&mut self, d: u32, sc: &Scope) -> String {
        let vs: Vec<String> = sc.of(&Ty::Int).iter().map(|v| v.name.clone()).collect();
        match self.rng.below(if d == 0 { 2 } else { 5 }) {
            0 => self.lit_int(),
            1 if !vs.is_empty() => vs[self.rng.below(vs.len() as u64) as usize].clone(),
            1 => self.lit_int(),
            2 => format!("bnd({}+{})", self.pure_int(d - 1, sc), self.pure_int(d - 1, sc)),
            3 => format!("bnd({}*{})", self.pure_int(d - 1, sc), self.pure_int(d - 1, sc)),
            _ => format!("abs({})", self.pure_int(d - 1, sc)),
        }
    }

    fn pure_float(&mut self, d: u32, sc: &Scope) -> String {
        let vs: Vec<String> = sc.of(&Ty::Float).iter().map(|v| v.name.clone()).collect();
        match self.rng.below(if d == 0 { 2 } else { 4 }) {
            0 => self.lit_float(),
            1 if !vs.is_empty() => vs[self.rng.below(vs.len() as u64) as usize].clone(),
            1 => self.lit_float(),
            2 => format!("clampf({}+{})", self.pure_float(d - 1, sc), self.pure_float(d - 1, sc)),
            _ => format!("clampf({}*{})", self.pure_float(d - 1, sc), self.pure_float(d - 1, sc)),
        }
    }

    /// An `Int` computed on SIMD vectors (never held in a variable: a vector lives in a register, E0456).
    fn simd_int(&mut self, d: u32, sc: &Scope) -> String {
        let lane = |g: &mut Gen| format!("({})%1000", g.pure_int(d.min(2), sc));
        let lane32 = |g: &mut Gen| format!("(({})%1000).to[I32]()", g.pure_int(d.min(2), sc));
        match self.rng.below(7) {
            0 => {
                self.mark("simd-i32x4");
                let v: Vec<String> = (0..4).map(|_| lane32(self)).collect();
                format!("(I32x4.of({})+I32x4.splat({})).sum()", v.join(","), lane32(self))
            }
            1 => {
                self.mark("simd-i32x4");
                let v: Vec<String> = (0..4).map(|_| lane32(self)).collect();
                format!("I32x4.of({}).cmp_gt(I32x4.splat({})).mask()", v.join(","), lane32(self))
            }
            2 => {
                self.mark("simd-i32x4");
                let (a, b): (Vec<String>, Vec<String>) = ((0..4).map(|_| lane32(self)).collect(), (0..4).map(|_| lane32(self)).collect());
                format!("I32x4.of({}).cmp_lt(I32x4.splat({})).select(I32x4.of({}),I32x4.splat(7)).sum()", a.join(","), lane32(self), b.join(","))
            }
            3 => {
                self.mark("simd-i64x2");
                format!("(I64x2.of({},{})+I64x2.splat({})).max_lane()", lane(self), lane(self), lane(self))
            }
            4 => {
                self.mark("simd-u8x16");
                let w = *self.rng.pick(&["0123456789abcdef", "Hello, World!!!!", "zzzzzzzzzzzzzzzz", "q,r,s one two 123"]);
                let w = &w[..16];
                format!("U8x16.load(\"{w}\".to_bytes(),0)[abs({})%16].to[Int]()", self.pure_int(d.min(2), sc))
            }
            5 => {
                self.mark("simd-u8x16");
                let w = *self.rng.pick(&["0123456789abcdef", "Hello, World!!!!", "zzzzzzzzzzzzzzzz"]);
                format!("U8x16.load(\"{w}\".to_bytes(),0).cmp_gt(U8x16.splat((abs({})%256).to[U8]())).mask()", self.pure_int(d.min(2), sc))
            }
            _ => {
                self.mark("simd-i32x4");
                let v: Vec<String> = (0..4).map(|_| lane32(self)).collect();
                format!("I32x4.of({}).min_lane().to[Int]()", v.join(","))
            }
        }
    }

    /// A `Float` made on SIMD vectors, `Float`s only when SIMD is on.
    fn simd_float(&mut self, d: u32, sc: &Scope) -> String {
        match self.rng.below(2) {
            0 => {
                self.mark("simd-f64x2");
                format!("clampf((F64x2.of({},{})*F64x2.splat({})).sum())", self.pure_float(d.min(2), sc), self.pure_float(d.min(2), sc), self.pure_float(d.min(2), sc))
            }
            _ => {
                self.mark("simd-f32x4");
                format!("(F32x4.splat(clampf({}).to[F32]())+F32x4.splat(clampf({}).to[F32]())).sum().to[Float]()", self.pure_float(d.min(2), sc), self.pure_float(d.min(2), sc))
            }
        }
    }

    // ------------------------------------------------------------------ statements of the new kinds
    fn stmt_new(&mut self, k: u64, sc: &mut Scope, d: u32, out: &mut String) {
        let d2 = d.min(2);
        match k {
            0 => {
                // sets of several element types
                let s = self.fresh("st");
                match self.rng.below(3) {
                    0 => {
                        self.mark("set-insert");
                        let (x, e) = (self.fresh("x"), self.ints_expr(d2, sc));
                        let _ = writeln!(out, "var {s}:Set[Int]=Set.new()\nfor {x} in {e}{{\n{s}.insert(abs({x})%11)\n}}");
                        let r = self.fresh("v");
                        let probe = self.int_expr(1, sc);
                        let _ = writeln!(out, "let {r}=bnd({s}.len()*100+{s}.to_list().sum()+(if {s}.remove(abs({probe})%11){{1}}else{{0}})+{s}.len())");
                        sc.vars.push(Var { name: r, ty: Ty::Int, mutable: false });
                    }
                    1 => {
                        self.mark("set-str");
                        let (x, e) = (self.fresh("x"), self.strs_expr(d2, sc));
                        let _ = writeln!(out, "var {s}:Set[Str]=Set.new()\nfor {x} in {e}{{\n{s}.insert({x})\n}}");
                        let r = self.fresh("v");
                        let _ = writeln!(out, "let {r}={s}.to_list().join(\"+\")");
                        sc.vars.push(Var { name: r, ty: Ty::Str, mutable: false });
                    }
                    _ => {
                        self.mark("set-tuple");
                        let (x, e) = (self.fresh("x"), self.ints_expr(d2, sc));
                        let _ = writeln!(out, "var {s}:Set[(Int,Int)]=Set.new()\nfor {x} in {e}{{\n{s}.insert((abs({x})%3,abs({x})%2))\n}}");
                        let r = self.fresh("v");
                        let probe = self.int_expr(1, sc);
                        let _ = writeln!(out, "let {r}={s}.len()+(if {s}.contains((abs({probe})%3,1)){{10}}else{{0}})");
                        sc.vars.push(Var { name: r, ty: Ty::Int, mutable: false });
                    }
                }
            }
            1 => {
                // `?` on a Res or an Opt returns early; a match on a Res otherwise
                let ret = self.current_ret();
                let n = self.fresh("v");
                if sc.can_return && ret == Ty::Res {
                    self.mark("question-res");
                    if self.chance(1, 2) && !self.recs.is_empty() {
                        self.mark("json");
                        self.mark("question-convert");
                        let i = self.rng.below(self.recs.len() as u64) as usize;
                        let r = self.rec_expr(i, d2, sc);
                        let rn = self.fresh("r");
                        let _ = writeln!(out, "let {rn}:{}={r}\nlet {n}=json.decode[{}](json.encode({rn}))?.mscore()", self.recs[i].name, self.recs[i].name);
                    } else {
                        let e = self.res_expr(d2, sc);
                        let _ = writeln!(out, "let {n}={e}?");
                    }
                    sc.vars.push(Var { name: n, ty: Ty::Int, mutable: false });
                } else if sc.can_return && ret == Ty::OptInt {
                    self.mark("question-opt");
                    let e = self.opt_expr(d2, sc);
                    let _ = writeln!(out, "let {n}={e}?");
                    sc.vars.push(Var { name: n, ty: Ty::Int, mutable: false });
                } else {
                    self.mark("res-match");
                    let e = self.res_expr(d2, sc);
                    let (q, m) = (self.fresh("q"), self.fresh("m"));
                    let mut inner = sc.clone();
                    inner.can_return = false;
                    inner.vars.push(Var { name: q.clone(), ty: Ty::Int, mutable: false });
                    let a = self.int_expr(d2, &inner);
                    let _ = writeln!(out, "let {n}=match {e}{{\nok({q})=>{a}\nerr({m})=>{m}.len()\n}}");
                    sc.vars.push(Var { name: n, ty: Ty::Int, mutable: false });
                }
            }
            2 => {
                // tuple patterns: a destructuring let, a for over `enumerate`, a swap
                match self.rng.below(3) {
                    0 => {
                        self.mark("tuple-let");
                        let (a, b) = (self.fresh("a"), self.fresh("b"));
                        let p = self.pair_expr(d2, sc);
                        let _ = writeln!(out, "let ({a},{b})={p}");
                        sc.vars.push(Var { name: a, ty: Ty::Int, mutable: false });
                        sc.vars.push(Var { name: b, ty: Ty::Str, mutable: false });
                    }
                    1 => {
                        self.mark("tuple-for");
                        let (acc, i, x) = (self.fresh("a"), self.fresh("i"), self.fresh("x"));
                        let src = self.ints_expr(d2, sc);
                        let _ = writeln!(out, "var {acc}=0\nfor ({i},{x}) in {src}.enumerate(){{\n{acc}=bnd({acc}*7+{i}*{x}+{i})\n}}");
                        sc.vars.push(Var { name: acc, ty: Ty::Int, mutable: true });
                    }
                    _ => {
                        self.mark("tuple-assign");
                        let (a, b) = (self.fresh("a"), self.fresh("b"));
                        let (x, y) = (self.int_expr(d2, sc), self.int_expr(d2, sc));
                        let _ = writeln!(out, "var {a}={x}\nvar {b}={y}\n({a},{b})=({b},bnd({a}+1))");
                        sc.vars.push(Var { name: a, ty: Ty::Int, mutable: true });
                        sc.vars.push(Var { name: b, ty: Ty::Int, mutable: true });
                    }
                }
            }
            3 => {
                // `loop` with `break`, and an inclusive range
                let (n, c) = (self.fresh("w"), self.fresh("c"));
                let k = self.rng.range(1, 6);
                if self.chance(1, 2) {
                    self.mark("loop");
                    let mut inner = sc.clone();
                    inner.vars.push(Var { name: c.clone(), ty: Ty::Int, mutable: false });
                    let e = self.int_expr(d2, &inner);
                    let _ = writeln!(out, "var {n}=0\nvar {c}=0\nloop{{\n{c}+=1\n{n}=bnd({n}*3+{e})\nif {c}>={k}{{\nbreak\n}}\n}}");
                } else {
                    self.mark("range-incl");
                    let mut inner = sc.clone();
                    inner.vars.push(Var { name: c.clone(), ty: Ty::Int, mutable: false });
                    let e = self.int_expr(d2, &inner);
                    let _ = writeln!(out, "var {n}=0\nfor {c} in 0..={k}{{\n{n}=bnd({n}+{e})\n}}");
                }
                sc.vars.push(Var { name: n, ty: Ty::Int, mutable: true });
            }
            4 => {
                // a `mut` parameter changes the caller's variable
                self.mark("mut-param");
                let n = self.fresh("l");
                let e = self.ints_expr(d2, sc);
                let v = self.int_expr(d2, sc);
                let m = self.fresh("m");
                let k = self.int_expr(d2, sc);
                let _ = writeln!(out, "var {n}={e}\naddto(mut {n},{v})\nvar {m}={k}\nbumpn(mut {m},{})", self.lit_int());
                sc.vars.push(Var { name: n, ty: Ty::Ints, mutable: true });
                sc.vars.push(Var { name: m, ty: Ty::Int, mutable: true });
            }
            5 => {
                // patterns of literals, alternatives, a guard and a wildcard
                let n = self.fresh("v");
                let t = self.rng.pick(&[Ty::Int, Ty::Str]).clone();
                if self.chance(1, 2) {
                    self.mark("match-int-lit");
                    self.mark("or-pattern");
                    let scrut = self.int_expr(d2, sc);
                    let x = self.fresh("x");
                    let (a, b, e) = (self.expr(&t, d2, sc), self.expr(&t, d2, sc), self.expr(&t, d2, sc));
                    let mut inner = sc.clone();
                    inner.vars.push(Var { name: x.clone(), ty: Ty::Int, mutable: false });
                    let c = self.expr(&t, d2, &inner);
                    let _ = writeln!(out, "let {n}=match abs({scrut})%6{{\n0=>{a}\n1|2=>{b}\n{x} if {x}>4=>{c}\n_=>{e}\n}}");
                } else {
                    self.mark("match-str-lit");
                    self.mark("or-pattern");
                    let scrut = self.str_expr(d2, sc);
                    let (a, b, e) = (self.expr(&t, d2, sc), self.expr(&t, d2, sc), self.expr(&t, d2, sc));
                    let _ = writeln!(out, "let {n}=match {scrut}{{\n\"a\"=>{a}\n\"ab\"|\"xyz\"=>{b}\n_=>{e}\n}}");
                }
                self.mark("match-guard");
                sc.vars.push(Var { name: n, ty: t, mutable: false });
            }
            6 => {
                // a guard on an option's payload
                self.mark("match-guard");
                let n = self.fresh("v");
                let o = self.opt_expr(d2, sc);
                let q = self.fresh("q");
                let mut inner = sc.clone();
                inner.can_return = false;
                inner.vars.push(Var { name: q.clone(), ty: Ty::Int, mutable: false });
                let (a, b, c) = (self.int_expr(d2, &inner), self.int_expr(d2, &inner), self.int_expr(d2, sc));
                let k = self.lit_int();
                let _ = writeln!(out, "let {n}=match {o}{{\nsome({q}) if {q}>{k}=>{a}\nsome({q})=>{b}\nnone=>{c}\n}}");
                sc.vars.push(Var { name: n, ty: Ty::Int, mutable: false });
            }
            7 => {
                // a `Buf` of packed numbers
                let b = self.fresh("bf");
                let i = self.fresh("i");
                let n = self.rng.range(1, 6);
                let mut inner = sc.clone();
                inner.vars.push(Var { name: i.clone(), ty: Ty::Int, mutable: false });
                let (ety, conv, back, rty) = match self.rng.below(4) {
                    0 => ("U8", "(abs({e})%256).to[U8]()", "{x}.to[Int]()", Ty::Int),
                    1 => ("U16", "(abs({e})%65536).to[U16]()", "{x}.to[Int]()", Ty::Int),
                    2 => ("U32", "(abs({e})%1000003).to[U32]()", "{x}.to[Int]()", Ty::Int),
                    _ => ("F32", "clampf({e}.to[Float]()/7.0).to[F32]()", "{x}.to[Float]()", Ty::Float),
                };
                self.mark("buf");
                let e = self.int_expr(d2, &inner);
                let set = conv.replace("{e}", &e);
                let _ = writeln!(out, "var {b}:Buf[{ety}]=Buf.new({n})");
                if self.chance(1, 3) {
                    self.mark("buf-fill");
                    let _ = writeln!(out, "{b}.fill({})", conv.replace("{e}", &self.lit_int().to_string()));
                }
                let r = self.fresh("v");
                let _ = writeln!(out, "for {i} in 0..{n}{{\n{b}[{i}]={set}\n}}");
                if rty == Ty::Int {
                    let _ = writeln!(out, "var {r}=0\nfor {i} in 0..{n}{{\n{r}=bnd({r}*5+{})\n}}", back.replace("{x}", &format!("{b}[{i}]")));
                } else {
                    let _ = writeln!(out, "var {r}=0.0\nfor {i} in 0..{n}{{\n{r}=clampf({r}+{})\n}}", back.replace("{x}", &format!("{b}[{i}]")));
                }
                sc.vars.push(Var { name: r, ty: rty, mutable: true });
            }
            8 => {
                // Shared and Atomic across spawned tasks
                self.mark("shared");
                self.mark("atomic");
                self.mark("task-scope");
                let (sh, at, r, v) = (self.fresh("sh"), self.fresh("at"), self.fresh("r"), self.fresh("v"));
                let (i, h, s) = (self.fresh("i"), self.fresh("h"), self.fresh("s"));
                let init = self.int_expr(d2, sc);
                let n = self.rng.range(1, 4);
                let (c1, c2) = (self.rng.range(1, 9), self.rng.range(1, 9));
                let upd = match self.rng.below(2) {
                    0 => format!("{sh}.update(|x|bnd(x*3+{i}+{c1}))"),
                    _ => {
                        self.mark("shared-modify");
                        format!("let _t={sh}.modify(|x|(bnd(x+{c1}),x))")
                    }
                };
                let at_op = match self.rng.below(3) {
                    0 => format!("{at}.add({i}+{c2})"),
                    1 => format!("{at}.store({i}*{c2})"),
                    _ => format!("let _o={at}.swap({i}+{c2})"),
                };
                let _ = writeln!(
                    out,
                    "let {sh}=Shared.new({init})\nlet {at}=Atomic.new(0)\nlet {r}=task.scope(|{s}|{{\nlet {h}=(0..{n}).map(|{i}|{s}.spawn(||{{\n{upd}\n{at_op}\nbnd({i}*{c1})\n}}))\n{h}.map(|q|q.join()).sum()\n}})\nlet {v}=bnd({sh}.get()+{at}.load()+{r})"
                );
                sc.vars.push(Var { name: v, ty: Ty::Int, mutable: false });
            }
            9 => {
                // a channel: a producer task and the consumer loop
                self.mark("channel");
                self.mark("task-scope");
                let (ch, s, acc, x, i, v) = (self.fresh("ch"), self.fresh("s"), self.fresh("acc"), self.fresh("x"), self.fresh("i"), self.fresh("v"));
                let (sd, seed) = (self.fresh("sd"), self.int_expr(d2, sc));
                let _ = writeln!(out, "let {sd}={seed}");
                let seed = sd;
                let n = self.rng.range(0, 5);
                let c = self.rng.range(1, 9);
                let make = if self.chance(1, 2) {
                    self.mark("channel-bounded");
                    format!("task.channel_bounded({})", self.rng.range(1, 3))
                } else {
                    "task.channel()".to_string()
                };
                let _ = writeln!(
                    out,
                    "let {ch}:task.Channel[Int]={make}\nlet {v}=task.scope(|{s}|{{\n{s}.spawn(||{{\nfor {i} in 0..{n}{{\n{ch}.send(bnd({i}*{c}+{seed}))\n}}\n{ch}.close()\n}})\nvar {acc}=0\nloop{{\nmatch {ch}.recv(){{\nsome({x})=>{acc}=bnd({acc}*3+{x})\nnone=>break\n}}\n}}\n{acc}\n}})"
                );
                sc.vars.push(Var { name: v, ty: Ty::Int, mutable: false });
            }
            10 => {
                // `select` over two channels
                self.mark("select");
                self.mark("channel");
                self.mark("task-scope");
                let (a, b, s, sum, v, i) = (self.fresh("ca"), self.fresh("cb"), self.fresh("s"), self.fresh("sum"), self.fresh("v"), self.fresh("i"));
                let (sd, seed) = (self.fresh("sd"), self.int_expr(d2, sc));
                let _ = writeln!(out, "let {sd}={seed}");
                let seed = sd;
                let (na, nb) = (self.rng.range(0, 3), self.rng.range(0, 3));
                let _ = writeln!(
                    out,
                    "let {a}:task.Channel[Int]=task.channel()\nlet {b}:task.Channel[Int]=task.channel()\nlet {v}=task.scope(|{s}|{{\n{s}.spawn(||{{\nfor {i} in 0..{na}{{\n{a}.send(bnd({seed}+{i}))\n}}\n{a}.close()\n}})\n{s}.spawn(||{{\nfor {i} in 0..{nb}{{\n{b}.send(bnd({seed}*{i}+7))\n}}\n{b}.close()\n}})\nvar {sum}=0\nloop{{\nmatch task.select([{a},{b}]){{\nsome((p,x))=>{sum}=bnd({sum}*3+x+p)\nnone=>break\n}}\n}}\n{sum}\n}})"
                );
                sc.vars.push(Var { name: v, ty: Ty::Int, mutable: false });
            }
            11 => {
                // `std.json`: a record or an enum through `encode` and `decode`, and a value built by hand
                self.mark("json");
                match self.rng.below(3) {
                    0 if !self.recs.is_empty() => {
                        self.mark("derive-json");
                        let i = self.rng.below(self.recs.len() as u64) as usize;
                        let name = self.recs[i].name.clone();
                        let r = self.rec_expr(i, d2, sc);
                        let (rn, t, ok, shape) = (self.fresh("r"), self.fresh("t"), self.fresh("v"), self.fresh("v"));
                        let _ = writeln!(
                            out,
                            "let {rn}={r}\nlet {t}=json.encode({rn})\nlet {ok}=json.decode[{name}]({t}).unwrap()=={rn}\nlet {shape}=match json.decode[{name}]({t}.replace(\"1\",\"x\")){{\nok(_)=>\"ok\"\nerr(e)=>e.show()\n}}"
                        );
                        sc.vars.push(Var { name: t, ty: Ty::Str, mutable: false });
                        sc.vars.push(Var { name: ok, ty: Ty::Bool, mutable: false });
                        sc.vars.push(Var { name: shape, ty: Ty::Str, mutable: false });
                    }
                    1 if !self.sums.is_empty() => {
                        self.mark("derive-json");
                        let i = self.rng.below(self.sums.len() as u64) as usize;
                        let name = self.sums[i].name.clone();
                        let e = self.sum_expr(i, d2, sc);
                        let (en, t, ok) = (self.fresh("e"), self.fresh("t"), self.fresh("v"));
                        let _ = writeln!(out, "let {en}={e}\nlet {t}=json.encode({en})\nlet {ok}=json.decode[{name}]({t}).unwrap()=={en}");
                        sc.vars.push(Var { name: t, ty: Ty::Str, mutable: false });
                        sc.vars.push(Var { name: ok, ty: Ty::Bool, mutable: false });
                    }
                    _ => {
                        self.mark("json-value");
                        let (xs, ss, f, t, same) = (self.ints_expr(d2, sc), self.strs_expr(d2, sc), self.float_expr(d2, sc), self.fresh("t"), self.fresh("v"));
                        let val = self.fresh("jv");
                        let _ = writeln!(
                            out,
                            "let {val}=json.Value.Items([json.Value.Items({xs}.map(|x|json.Value.Integer(x))),json.Value.Items({ss}.map(|x|json.Value.Text(x))),json.Value.Number({f}),json.Value.Null,json.Value.Fields([(\"k\",json.Value.Boolean(true)),(\"é\\n\",json.Value.Text(\"\\\"\\\\\"))])])\nlet {t}=json.print({val})\nlet {same}=json.parse({t}).unwrap()=={val}"
                        );
                        sc.vars.push(Var { name: t, ty: Ty::Str, mutable: false });
                        sc.vars.push(Var { name: same, ty: Ty::Bool, mutable: false });
                    }
                }
            }
            12 => {
                // Bytes
                self.mark("bytes");
                let (b, v, w) = (self.fresh("by"), self.fresh("v"), self.fresh("v"));
                let s = self.str_expr(d2, sc);
                let (i, j) = (self.int_expr(d2, sc), self.int_expr(d2, sc));
                let _ = writeln!(
                    out,
                    "let {b}={s}.to_bytes()\nlet {v}=bnd({b}.len()*31+byat({b},{i})+{b}[0..abs({j})%({b}.len()+1)].len())\nlet {w}={b}[abs({i})%({b}.len()+1)..{b}.len()].text().unwrap_or(\"-\")"
                );
                sc.vars.push(Var { name: v, ty: Ty::Int, mutable: false });
                sc.vars.push(Var { name: w, ty: Ty::Str, mutable: false });
            }
            13 => {
                // methods of a record: one that reads, one that changes `self`
                if self.recs.is_empty() {
                    return;
                }
                self.mark("method");
                let mut vs: Vec<Var> = sc.vars.iter().filter(|v| v.mutable && matches!(v.ty, Ty::Rec(_))).cloned().collect();
                if vs.is_empty() {
                    let i = self.rng.below(self.recs.len() as u64) as usize;
                    let n = self.fresh("r");
                    let e = self.rec_expr(i, d2, sc);
                    let _ = writeln!(out, "var {n}={e}");
                    let v = Var { name: n, ty: Ty::Rec(i), mutable: true };
                    sc.vars.push(v.clone());
                    vs.push(v);
                }
                let v = vs[self.rng.below(vs.len() as u64) as usize].clone();
                self.mark("method-mut-self");
                // (the argument is a `let` of its own: a value lent as `mut` cannot be read in the same call, E0452)
                let (kn, k) = (self.fresh("k"), self.int_expr(d2, sc));
                let _ = writeln!(out, "let {kn}={k}
{}.bump({kn})", v.name);
                let r = self.fresh("v");
                let _ = writeln!(out, "let {r}={}.mscore()", v.name);
                sc.vars.push(Var { name: r, ty: Ty::Int, mutable: false });
                self.mark("comptime-reflect");
                let r = self.fresh("v");
                let _ = writeln!(out, "let {r}={}.desc()", v.name);
                sc.vars.push(Var { name: r, ty: Ty::Str, mutable: false });
            }
            14 => {
                // a generic struct holding any of a few types
                self.mark("generic-struct");
                let t = self.rng.pick(&[Ty::Int, Ty::Str, Ty::Ints, Ty::Float, Ty::Pair]).clone();
                let (b, v) = (self.fresh("bx"), self.fresh("v"));
                let e = self.expr(&t, d2, sc);
                let _ = writeln!(out, "let {b}=Box{{v:{e}}}\nlet {v}={b}.v");
                sc.vars.push(Var { name: v, ty: t, mutable: false });
            }
            15 => {
                // a fixed array: indexed assignment, `for` over it
                self.mark("array");
                self.mark("array-assign");
                let (a, acc, x) = (self.fresh("ar"), self.fresh("a"), self.fresh("x"));
                let e = self.arr_expr(d2, sc);
                let (i, v) = (self.int_expr(d2, sc), self.int_expr(d2, sc));
                let _ = writeln!(out, "var {a}={e}\n{a}[abs({i})%3]={v}\nvar {acc}=0\nfor {x} in {a}{{\n{acc}=bnd({acc}*3+{x})\n}}");
                sc.vars.push(Var { name: a, ty: Ty::Arr, mutable: true });
                sc.vars.push(Var { name: acc, ty: Ty::Int, mutable: true });
            }
            16 => {
                // an `OrdMap` keeps the order of insertion
                self.mark("ordmap");
                let (m, w, k) = (self.fresh("om"), self.fresh("w"), self.fresh("k"));
                let src = self.strs_expr(d2, sc);
                let _ = writeln!(out, "var {m}:OrdMap[Str,Int]=OrdMap.new()\nfor {w} in {src}{{\n{m}[{w}]+=1\n}}");
                let (ks, vs) = (self.fresh("v"), self.fresh("v"));
                let _ = writeln!(out, "let {ks}={m}.keys()\nlet {vs}={m}.values()\nlet {k}={m}.len()");
                sc.vars.push(Var { name: ks, ty: Ty::Strs, mutable: false });
                sc.vars.push(Var { name: vs, ty: Ty::Ints, mutable: false });
                sc.vars.push(Var { name: k, ty: Ty::Int, mutable: false });
            }
            17 => {
                // `defer` runs when the function ends, whichever way
                self.mark("defer");
                let n = self.fresh("d");
                let _ = writeln!(out, "defer print(\"{n}\")");
            }
            18 => {
                // a generic enum
                self.mark("generic-enum");
                let (t, n, v) = (self.fresh("t"), self.fresh("v"), self.fresh("q"));
                let ints = self.chance(1, 2);
                let (ty, pay) = if ints { ("Int", self.int_expr(d2, sc)) } else { ("Str", self.str_expr(d2, sc)) };
                let node = format!("Tree.Node({pay},{})", self.int_expr(d2, sc));
                let init = if self.chance(1, 4) { "Tree.Leaf".to_string() } else { node };
                let (p, q) = (self.fresh("p"), self.fresh("k"));
                let used = if ints { format!("bnd({p}*{q})") } else { format!("{p}.len()+{q}") };
                let _ = v;
                let _ = writeln!(out, "let {t}:Tree[{ty}]={init}
let {n}=match {t}{{
Leaf=>0
Node({p},{q})=>{used}
}}");
                sc.vars.push(Var { name: n, ty: Ty::Int, mutable: false });
            }
            _ => {
                // a closure that captures and is called through another, with a block body
                self.mark("closure-block");
                let (n, x, y) = (self.fresh("k"), self.fresh("x"), self.fresh("y"));
                let mut inner = sc.clone();
                inner.can_return = false;
                inner.vars.push(Var { name: x.clone(), ty: Ty::Int, mutable: false });
                let e = self.int_expr(d2, &inner);
                let _ = writeln!(out, "let {n}=|{x}|{{\nlet {y}={e}\nbnd({y}*2+{x})\n}}");
                sc.vars.push(Var { name: n, ty: Ty::Clo, mutable: false });
            }
        }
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
    g.simd = g.chance(1, 6);
    g.gen_types(&mut out);
    out.push_str(PRELUDE);
    for r in &g.recs {
        let _ = writeln!(out, "impl Scale for {0}{{
fn scale(self,k:Int)->{0}{{
var r=self
r.bump(k)
r
}}
}}", r.name);
    }
    for i in 0..g.rng.range(0, 2) {
        let name = format!("C{i}");
        let _ = writeln!(out, "const {name}=comptime ct({})", g.rng.range(1, 40));
        g.consts.push(name);
    }
    let with_tasks = g.chance(1, 2);
    if with_tasks {
        g.mark("task-scope");
        g.mark("spawn");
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
        } else if f.ret == Ty::OptInt || f.ret == Ty::Res {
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
        g.mark("trap");
    }
    out.push_str("}
");
    Program { source: out, expect, features: g.feats }
}

/// One program per kind of trap (the table above): `(kind, source)`; each prints a line, then traps.
pub fn trap_programs() -> Vec<(&'static str, String)> {
    TRAPS.iter().map(|(kind, helper, call)| (*kind, format!("fn bnd(x:Int)->Int{{\nx%1000003\n}}\n{helper}fn main(){{\nprint(\"before the trap\")\nprint({call})\n}}\n"))).collect()
}
