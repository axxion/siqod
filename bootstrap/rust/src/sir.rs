//! SIR: the Siqod intermediate representation.
//!
//! SSA form with block parameters instead of phi nodes. Every function is
//! monomorphic: all types are concrete `TyId`s. Aggregates (structs, enums,
//! tuples) are first-class values here; their memory layout is decided later
//! by the backend.
//!
//! Mutable value semantics map onto SSA directly: a `mut` parameter is
//! copied in and copied out. A function with `mut` parameters returns a
//! tuple `(result, mut_1, ..., mut_n)` and the caller writes the updated
//! values back. Exclusivity makes this equivalent to in-place mutation, and
//! the backend turns it back into in-place updates.

use std::collections::HashMap;
use std::fmt::Write;

use crate::tyctx::TyCtx;
use crate::types::{AdtId, TyId};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Value(pub u32);

/// Functions a trap's call trace leaves out: what the compiler adds around functions that wait
/// (`coro.rs`, names with `$`) and the scheduler of `std.task` (`task.sys_...`).
pub fn hidden_in_traces(name: &str) -> bool {
    name.contains('$') || name.starts_with("task.sys_")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct BlockId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FuncId(pub u32);

#[derive(Clone, Debug, PartialEq)]
pub enum Const {
    Int(i128),
    Float(f64),
    Bool(bool),
    Char(char),
    Str(String),
    Unit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BinOp {
    /// Arithmetic traps on overflow and on division by zero.
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    And,
    Or,
    Xor,
    Shl,
    Shr,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnOp {
    Neg,
    Not,
    BitNot,
}

#[derive(Clone, Debug)]
pub enum Inst {
    Const(Const),
    Bin(BinOp, Value, Value),
    Un(UnOp, Value),
    Call(FuncId, Vec<Value>),
    /// Call a closure value.
    CallIndirect(Value, Vec<Value>),
    /// Foreign function (`extern "c"`).
    CallExtern(String, Vec<Value>),
    /// Operation provided by the runtime or the core library.
    Builtin(String, Vec<Value>),
    Tuple(Vec<Value>),
    TupleGet(Value, u32),
    Struct(AdtId, Vec<Value>),
    Field(Value, u32),
    /// Copy of the struct with one field replaced.
    SetField(Value, u32, Value),
    /// `Field` for a field that is updated in place and stored back with `PutField`: when
    /// the struct is unique the reference is taken over instead of duplicated, so the
    /// update does not see a shared value and copy it.
    TakeField(Value, u32),
    /// `SetField` after a `TakeField` of the same field: a unique struct is updated
    /// without releasing the field (it was taken), a shared one is copied as usual.
    PutField(Value, u32, Value),
    Variant(AdtId, u32, Vec<Value>),
    /// Variant index of an enum value.
    Tag(Value),
    /// Field `field` of variant `variant` (the value must hold that variant).
    VariantField(Value, u32, u32),
    /// `VariantField` of a frame that gives every field up to a `Reuse` of it (`coro`): when the
    /// frame is unique the reference is taken over instead of duplicated.
    TakeVariantField(Value, u32, u32),
    /// `Variant` built in the memory of the frame `old`, whose fields were all taken, when it is
    /// unique; otherwise a new one, `old` losing a reference. Frames are allocated at the size of
    /// their largest variant, so any variant fits.
    Reuse(Value, AdtId, u32, Vec<Value>),
    /// Closure value: function plus captured values (passed as its first parameters).
    Closure(FuncId, Vec<Value>),
    /// Inline `asm`: its text (operands written `{0}`, `{1}`, ...) and the operands; the result is `rax`.
    Asm(String, Vec<Value>),
    /// Take one more reference to a heap value.
    Dup(Value),
    /// Release one reference; the object is freed when the count reaches zero.
    Drop(Value),
}

#[derive(Clone, Debug)]
pub enum Term {
    Jump(BlockId, Vec<Value>),
    Branch(Value, BlockId, Vec<Value>, BlockId, Vec<Value>),
    /// Jump on an integer (enum tag). Targets take no parameters.
    Switch(Value, Vec<(u32, BlockId)>, BlockId),
    Return(Value),
    /// A trap with its message and source position (t of ValueData).
    Trap(String, u32),
    Unreachable,
}

impl Term {
    pub fn successors(&self) -> Vec<BlockId> {
        match self {
            Term::Jump(b, _) => vec![*b],
            Term::Branch(_, a, _, b, _) => vec![*a, *b],
            Term::Switch(_, cases, d) => cases.iter().map(|(_, b)| *b).chain(std::iter::once(*d)).collect(),
            _ => vec![],
        }
    }

    pub fn uses(&self) -> Vec<Value> {
        match self {
            Term::Jump(_, a) => a.clone(),
            Term::Branch(c, _, a, _, b) => std::iter::once(*c).chain(a.iter().copied()).chain(b.iter().copied()).collect(),
            Term::Switch(v, _, _) => vec![*v],
            Term::Return(v) => vec![*v],
            _ => vec![],
        }
    }
}

impl Inst {
    pub fn uses(&self) -> Vec<Value> {
        match self {
            Inst::Const(_) => vec![],
            Inst::Bin(_, a, b) | Inst::SetField(a, _, b) | Inst::PutField(a, _, b) => vec![*a, *b],
            Inst::Dup(a) | Inst::Drop(a) | Inst::Un(_, a) | Inst::TupleGet(a, _) | Inst::Field(a, _) | Inst::Tag(a) | Inst::VariantField(a, _, _) | Inst::TakeField(a, _) | Inst::TakeVariantField(a, _, _) => vec![*a],
            Inst::Call(_, xs) | Inst::CallExtern(_, xs) | Inst::Builtin(_, xs) | Inst::Tuple(xs) | Inst::Struct(_, xs) | Inst::Variant(_, _, xs) | Inst::Closure(_, xs) | Inst::Asm(_, xs) => xs.clone(),
            Inst::CallIndirect(f, xs) | Inst::Reuse(f, _, _, xs) => std::iter::once(*f).chain(xs.iter().copied()).collect(),
        }
    }
}

#[derive(Clone, Debug)]
pub enum ValueDef {
    Inst(Inst),
    /// Parameter `index` of a block.
    Param(BlockId, u32),
}

#[derive(Clone, Debug)]
pub struct ValueData {
    pub ty: TyId,
    pub def: ValueDef,
    /// Source position plus one (0: none), for traces of native traps; `INLINED` plus an index into
    /// `Func::inlined` for code the optimizer inlined.
    pub at: u32,
}

/// Marks a position (`ValueData::at`) that is an entry of `Func::inlined`.
pub const INLINED: u32 = 1 << 31;

/// A position in inlined code: `at` in `callee`, inlined at position `call` of the function (which
/// may itself be inlined code).
#[derive(Clone, Debug, PartialEq)]
pub struct Inlined {
    pub at: u32,
    pub callee: String,
    pub call: u32,
}

#[derive(Clone, Debug)]
pub struct Block {
    pub params: Vec<Value>,
    pub insts: Vec<Value>,
    pub term: Option<Term>,
}

#[derive(Clone, Debug)]
pub struct Func {
    pub name: String,
    pub params: Vec<TyId>,
    /// Declared result type (without the copied-out `mut` parameters).
    pub ret: TyId,
    /// Indices of `mut` parameters, returned after the result.
    pub mut_params: Vec<usize>,
    /// Per parameter: borrowed (the caller keeps ownership) or owned.
    pub borrowed: Vec<bool>,
    /// Marked `@inline`: the optimizer inlines it at every call site that is not recursive.
    pub inline: bool,
    pub blocks: Vec<Block>,
    pub values: Vec<ValueData>,
    /// Source position (as in `ValueData::at`) given to the values `push` and `add_param` make.
    pub pos: u32,
    /// The positions of inlined code (`INLINED` in `ValueData::at`).
    pub inlined: Vec<Inlined>,
    /// Per value (set by `rc`): a load the native code reads without a reference of its own, whose
    /// `drop`s it leaves out (`rc::borrowed_loads`). Empty when there are none.
    pub borrowed_loads: Vec<bool>,
}

impl Func {
    /// For each value that is a call, builtin, field load or field update: a bit per argument (the first 32) that
    /// nothing reads afterwards, so it can be handed over instead of copied. A `drop`
    /// reads nothing: it only matters to the reference-count checks.
    pub fn dead_args(&self) -> (Vec<u32>, Vec<u32>) {
        let n = self.values.len();
        let words = n.div_ceil(64);
        let nb = self.blocks.len();
        let set = |s: &mut [u64], v: Value| s[v.0 as usize / 64] |= 1 << (v.0 % 64);
        let clear = |s: &mut [u64], v: Value| s[v.0 as usize / 64] &= !(1 << (v.0 % 64));
        let has = |s: &[u64], v: Value| s[v.0 as usize / 64] >> (v.0 % 64) & 1 == 1;
        let mut live_in = vec![vec![0u64; words]; nb];
        // Liveness at the start of each block, to a fixed point.
        let mut changed = true;
        while changed {
            changed = false;
            for b in (0..nb).rev() {
                let block = &self.blocks[b];
                let mut live = vec![0u64; words];
                if let Some(t) = &block.term {
                    for s in t.successors() {
                        for (w, x) in live.iter_mut().zip(&live_in[s.0 as usize]) {
                            *w |= x;
                        }
                    }
                    t.uses().into_iter().for_each(|u| set(&mut live, u));
                }
                for &v in block.insts.iter().rev() {
                    clear(&mut live, v);
                    if let ValueDef::Inst(i) = &self.values[v.0 as usize].def {
                        if !matches!(i, Inst::Drop(_)) {
                        i.uses().into_iter().for_each(|u| set(&mut live, u));
                    }
                    }
                }
                block.params.iter().for_each(|&p| clear(&mut live, p));
                if live != live_in[b] {
                    live_in[b] = live;
                    changed = true;
                }
            }
        }
        let mut kills = vec![0u32; n];
        let mut term_kills = vec![0u32; nb];
        for (bi, block) in self.blocks.iter().enumerate() {
            let mut live = vec![0u64; words];
            if let Some(t) = &block.term {
                for s in t.successors() {
                    for (w, x) in live.iter_mut().zip(&live_in[s.0 as usize]) {
                        *w |= x;
                    }
                }
                let uses = t.uses();
                for (k, &u) in uses.iter().enumerate().take(32) {
                    if !has(&live, u) && uses.iter().filter(|&&x| x == u).count() == 1 {
                        term_kills[bi] |= 1 << k;
                    }
                }
                uses.into_iter().for_each(|u| set(&mut live, u));
            }
            for &v in block.insts.iter().rev() {
                if let ValueDef::Inst(i @ (Inst::Builtin(..) | Inst::Call(..) | Inst::TupleGet(..) | Inst::Field(..) | Inst::SetField(..) | Inst::PutField(..))) = &self.values[v.0 as usize].def {
                    let args = i.uses();
                    for (k, &a) in args.iter().enumerate().take(32) {
                        if !has(&live, a) && args.iter().filter(|&&x| x == a).count() == 1 {
                            kills[v.0 as usize] |= 1 << k;
                        }
                    }
                }
                clear(&mut live, v);
                if let ValueDef::Inst(i) = &self.values[v.0 as usize].def {
                    if !matches!(i, Inst::Drop(_)) {
                        i.uses().into_iter().for_each(|u| set(&mut live, u));
                    }
                }
            }
        }
        (kills, term_kills)
    }

    pub fn new(name: String, params: Vec<TyId>, ret: TyId, mut_params: Vec<usize>) -> Func {
        let borrowed = vec![false; params.len()];
        let mut f = Func { name, params: params.clone(), ret, mut_params, borrowed, inline: false, blocks: vec![], values: vec![], pos: 0, inlined: vec![], borrowed_loads: vec![] };
        let entry = f.new_block();
        for t in params {
            f.add_param(entry, t);
        }
        f
    }

    /// The position of `at` in `callee`, inlined here at position `call`.
    pub fn inlined_at(&mut self, at: u32, callee: &str, call: u32) -> u32 {
        let k = match self.inlined.iter().position(|x| x.at == at && x.callee == callee && x.call == call) {
            Some(k) => k,
            None => {
                self.inlined.push(Inlined { at, callee: callee.to_string(), call });
                self.inlined.len() - 1
            }
        };
        INLINED | k as u32
    }

    pub fn entry(&self) -> BlockId {
        BlockId(0)
    }

    pub fn new_block(&mut self) -> BlockId {
        self.blocks.push(Block { params: vec![], insts: vec![], term: None });
        BlockId(self.blocks.len() as u32 - 1)
    }

    pub fn add_param(&mut self, b: BlockId, ty: TyId) -> Value {
        let idx = self.blocks[b.0 as usize].params.len() as u32;
        let v = Value(self.values.len() as u32);
        self.values.push(ValueData { ty, def: ValueDef::Param(b, idx), at: self.pos });
        self.blocks[b.0 as usize].params.push(v);
        v
    }

    pub fn push(&mut self, b: BlockId, inst: Inst, ty: TyId) -> Value {
        let v = Value(self.values.len() as u32);
        self.values.push(ValueData { ty, def: ValueDef::Inst(inst), at: self.pos });
        self.blocks[b.0 as usize].insts.push(v);
        v
    }

    pub fn ty(&self, v: Value) -> TyId {
        self.values[v.0 as usize].ty
    }

    pub fn block(&self, b: BlockId) -> &Block {
        &self.blocks[b.0 as usize]
    }

    pub fn preds(&self) -> Vec<Vec<BlockId>> {
        let mut preds = vec![vec![]; self.blocks.len()];
        for (i, b) in self.blocks.iter().enumerate() {
            if let Some(t) = &b.term {
                for s in t.successors() {
                    preds[s.0 as usize].push(BlockId(i as u32));
                }
            }
        }
        preds
    }

    /// Blocks in reverse postorder from the entry.
    pub fn rpo(&self) -> Vec<BlockId> {
        let mut seen = vec![false; self.blocks.len()];
        let mut post = vec![];
        let mut stack = vec![(BlockId(0), 0usize)];
        seen[0] = true;
        while let Some((b, i)) = stack.pop() {
            let succ = self.blocks[b.0 as usize].term.as_ref().map(|t| t.successors()).unwrap_or_default();
            if i < succ.len() {
                stack.push((b, i + 1));
                let s = succ[i];
                if !seen[s.0 as usize] {
                    seen[s.0 as usize] = true;
                    stack.push((s, 0));
                }
            } else {
                post.push(b);
            }
        }
        post.reverse();
        post
    }

    /// Delete blocks unreachable from the entry and renumber the rest.
    pub fn remove_unreachable(&mut self) {
        let order = self.rpo();
        if order.len() == self.blocks.len() {
            return;
        }
        let mut keep: Vec<BlockId> = order.clone();
        keep.sort();
        let map: HashMap<BlockId, BlockId> = keep.iter().enumerate().map(|(i, b)| (*b, BlockId(i as u32))).collect();
        let old = std::mem::take(&mut self.blocks);
        for b in keep {
            let mut blk = old[b.0 as usize].clone();
            if let Some(t) = &mut blk.term {
                match t {
                    Term::Jump(x, _) => *x = map[x],
                    Term::Branch(_, a, _, b, _) => {
                        *a = map[a];
                        *b = map[b];
                    }
                    Term::Switch(_, cases, d) => {
                        for (_, c) in cases.iter_mut() {
                            *c = map[c];
                        }
                        *d = map[d];
                    }
                    _ => {}
                }
            }
            self.blocks.push(blk);
        }
        for v in &mut self.values {
            if let ValueDef::Param(b, i) = v.def
                && let Some(nb) = map.get(&b)
            {
                v.def = ValueDef::Param(*nb, i);
            }
        }
    }

    /// Immediate dominators (Cooper, Harvey, Kennedy). Unreachable blocks map to `None`.
    pub fn idoms(&self) -> Vec<Option<BlockId>> {
        let rpo = self.rpo();
        let mut order = vec![usize::MAX; self.blocks.len()];
        for (i, b) in rpo.iter().enumerate() {
            order[b.0 as usize] = i;
        }
        let preds = self.preds();
        let mut idom: Vec<Option<BlockId>> = vec![None; self.blocks.len()];
        idom[0] = Some(BlockId(0));
        let intersect = |idom: &Vec<Option<BlockId>>, mut a: BlockId, mut b: BlockId| {
            while a != b {
                while order[a.0 as usize] > order[b.0 as usize] {
                    a = idom[a.0 as usize].unwrap();
                }
                while order[b.0 as usize] > order[a.0 as usize] {
                    b = idom[b.0 as usize].unwrap();
                }
            }
            a
        };
        let mut changed = true;
        while changed {
            changed = false;
            for &b in rpo.iter().skip(1) {
                let mut new: Option<BlockId> = None;
                for &p in &preds[b.0 as usize] {
                    if idom[p.0 as usize].is_none() {
                        continue;
                    }
                    new = Some(match new {
                        None => p,
                        Some(n) => intersect(&idom, p, n),
                    });
                }
                if new.is_some() && idom[b.0 as usize] != new {
                    idom[b.0 as usize] = new;
                    changed = true;
                }
            }
        }
        idom
    }

    /// Structural and SSA checks. Returns a list of problems (empty when valid).
    pub fn verify(&self) -> Vec<String> {
        let mut errs = vec![];
        let n = self.blocks.len() as u32;
        // Definition site of every value: (block, position); params are position 0.
        let mut def_at: Vec<Option<(BlockId, usize)>> = vec![None; self.values.len()];
        for (bi, b) in self.blocks.iter().enumerate() {
            let bid = BlockId(bi as u32);
            for &p in &b.params {
                def_at[p.0 as usize] = Some((bid, 0));
            }
            for (i, &v) in b.insts.iter().enumerate() {
                if def_at[v.0 as usize].is_some() {
                    errs.push(format!("v{} defined twice", v.0));
                }
                def_at[v.0 as usize] = Some((bid, i + 1));
            }
            match &b.term {
                None => errs.push(format!("b{bi} has no terminator")),
                Some(t) => {
                    for s in t.successors() {
                        if s.0 >= n {
                            errs.push(format!("b{bi} jumps to missing b{}", s.0));
                        }
                    }
                    let check_args = |errs: &mut Vec<String>, target: &BlockId, args: &Vec<Value>| {
                        if target.0 < n && self.blocks[target.0 as usize].params.len() != args.len() {
                            errs.push(format!("b{bi} passes {} args to b{} which takes {}", args.len(), target.0, self.blocks[target.0 as usize].params.len()));
                        }
                    };
                    match t {
                        Term::Jump(x, a) => check_args(&mut errs, x, a),
                        Term::Branch(_, x, a, y, c) => {
                            check_args(&mut errs, x, a);
                            check_args(&mut errs, y, c);
                        }
                        Term::Switch(_, cases, d) => {
                            for target in cases.iter().map(|(_, b)| b).chain(std::iter::once(d)) {
                                check_args(&mut errs, target, &vec![]);
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
        if !errs.is_empty() {
            return errs;
        }
        // Every use is dominated by its definition.
        let idom = self.idoms();
        let dominates = |a: BlockId, mut b: BlockId| loop {
            if a == b {
                return true;
            }
            match idom[b.0 as usize] {
                Some(p) if p != b => b = p,
                _ => return false,
            }
        };
        for (bi, b) in self.blocks.iter().enumerate() {
            let bid = BlockId(bi as u32);
            if idom[bi].is_none() {
                continue; // unreachable
            }
            let mut check = |v: Value, pos: usize, what: &str| match def_at.get(v.0 as usize).copied().flatten() {
                None => errs.push(format!("{what} in b{bi} uses undefined v{}", v.0)),
                Some((db, dpos)) => {
                    let ok = if db == bid { dpos < pos || (dpos == 0 && pos >= 1) || dpos == 0 } else { dominates(db, bid) };
                    if !ok {
                        errs.push(format!("{what} in b{bi} uses v{} which does not dominate it", v.0));
                    }
                }
            };
            for (i, &v) in b.insts.iter().enumerate() {
                if let ValueDef::Inst(inst) = &self.values[v.0 as usize].def {
                    for u in inst.uses() {
                        check(u, i + 1, &format!("v{}", v.0));
                    }
                }
            }
            if let Some(t) = &b.term {
                for u in t.uses() {
                    check(u, usize::MAX, "terminator");
                }
            }
        }
        errs
    }
}

#[derive(Clone, Debug, Default)]
pub struct Program {
    pub funcs: Vec<Func>,
    /// `fn main`, if the module has one.
    pub main: Option<FuncId>,
    /// Test name and the function running it.
    pub tests: Vec<(String, FuncId)>,
    /// Property name, the function taking the generated inputs, and its parameter names.
    pub props: Vec<(String, FuncId, Vec<String>)>,
    /// Foreign function name -> the library providing it (`c` for the C runtime).
    pub externs: std::collections::HashMap<String, String>,
    /// `comptime` expressions: the function computing each, and where it is written.
    pub comptime: Vec<(FuncId, crate::source::Span)>,
    /// The program's files, for the source lines of native traces.
    pub files: Vec<SrcFile>,
}

/// A file of the program's text: its name, byte range and the offsets where its lines start.
#[derive(Clone, Debug, Default)]
pub struct SrcFile {
    pub name: String,
    pub lo: u32,
    pub hi: u32,
    pub lines: Vec<u32>,
}

impl Program {
    pub fn func(&self, id: FuncId) -> &Func {
        &self.funcs[id.0 as usize]
    }

    pub fn verify(&self) -> Vec<String> {
        let mut out = vec![];
        for f in &self.funcs {
            for e in f.verify() {
                out.push(format!("{}: {e}", f.name));
            }
        }
        out
    }

    pub fn print(&self, cx: &TyCtx) -> String {
        let mut s = String::new();
        for (i, f) in self.funcs.iter().enumerate() {
            if i > 0 {
                s.push('\n');
            }
            print_func(&mut s, self, f, cx);
        }
        s
    }
}

fn vlist(vs: &[Value]) -> String {
    vs.iter().map(|v| format!("v{}", v.0)).collect::<Vec<_>>().join(", ")
}

fn print_func(s: &mut String, p: &Program, f: &Func, cx: &TyCtx) {
    let _ = writeln!(s, "fn {} -> {} {{", f.name, cx.show(f.ret));
    for (bi, b) in f.blocks.iter().enumerate() {
        let params: Vec<String> = b.params.iter().map(|v| format!("v{}: {}", v.0, cx.show(f.ty(*v)))).collect();
        let _ = writeln!(s, "b{bi}({}):", params.join(", "));
        for &v in &b.insts {
            let ValueDef::Inst(inst) = &f.values[v.0 as usize].def else { continue };
            let rhs = match inst {
                Inst::Const(c) => match c {
                    Const::Int(i) => format!("const {i}"),
                    Const::Float(x) => format!("const {x:?}"),
                    Const::Bool(b) => format!("const {b}"),
                    Const::Char(c) => format!("const {c:?}"),
                    Const::Str(t) => format!("const {t:?}"),
                    Const::Unit => "const ()".into(),
                },
                Inst::Bin(op, a, b) => format!("{} v{}, v{}", format!("{op:?}").to_lowercase(), a.0, b.0),
                Inst::Un(op, a) => format!("{} v{}", format!("{op:?}").to_lowercase(), a.0),
                Inst::Call(fid, args) => format!("call {}({})", p.funcs.get(fid.0 as usize).map_or("?", |f| f.name.as_str()), vlist(args)),
                Inst::CallIndirect(c, args) => format!("call_indirect v{}({})", c.0, vlist(args)),
                Inst::CallExtern(n, args) => format!("call_extern {n}({})", vlist(args)),
                Inst::Builtin(n, args) => format!("builtin {n}({})", vlist(args)),
                Inst::Tuple(xs) => format!("tuple({})", vlist(xs)),
                Inst::TupleGet(t, i) => format!("tuple_get v{}.{i}", t.0),
                Inst::Struct(a, xs) => format!("struct {}({})", cx.adt(*a).name, vlist(xs)),
                Inst::Field(v, i) => format!("field v{}.{i}", v.0),
                Inst::SetField(v, i, x) => format!("set_field v{}.{i} = v{}", v.0, x.0),
                Inst::TakeField(v, i) => format!("take_field v{}.{i}", v.0),
                Inst::PutField(v, i, x) => format!("put_field v{}.{i} = v{}", v.0, x.0),
                Inst::Variant(a, i, xs) => format!("variant {}.{i}({})", cx.adt(*a).name, vlist(xs)),
                Inst::Tag(v) => format!("tag v{}", v.0),
                Inst::VariantField(v, vi, fi) => format!("variant_field v{}.{vi}.{fi}", v.0),
                Inst::TakeVariantField(v, vi, fi) => format!("take_variant_field v{}.{vi}.{fi}", v.0),
                Inst::Reuse(old, a, i, xs) => format!("reuse v{} as {}.{i}({})", old.0, cx.adt(*a).name, vlist(xs)),
                Inst::Closure(fid, xs) => format!("closure {}({})", p.funcs.get(fid.0 as usize).map_or("?", |f| f.name.as_str()), vlist(xs)),
                Inst::Asm(a, xs) => format!("asm {a:?}({})", vlist(xs)),
                Inst::Dup(a) => format!("dup v{}", a.0),
                Inst::Drop(a) => format!("drop v{}", a.0),
            };
            let _ = writeln!(s, "  v{}: {} = {rhs}", v.0, cx.show(f.ty(v)));
        }
        let term = match &b.term {
            None => "<no terminator>".into(),
            Some(Term::Jump(t, a)) => format!("jump b{}({})", t.0, vlist(a)),
            Some(Term::Branch(c, x, a, y, b2)) => format!("branch v{}, b{}({}), b{}({})", c.0, x.0, vlist(a), y.0, vlist(b2)),
            Some(Term::Switch(v, cases, d)) => {
                let cs: Vec<String> = cases.iter().map(|(k, b)| format!("{k} => b{}", b.0)).collect();
                format!("switch v{} [{}], default b{}", v.0, cs.join(", "), d.0)
            }
            Some(Term::Return(v)) => format!("return v{}", v.0),
            Some(Term::Trap(m, _)) => format!("trap {m:?}"),
            Some(Term::Unreachable) => "unreachable".into(),
        };
        let _ = writeln!(s, "  {term}");
    }
    s.push_str("}\n");
}
