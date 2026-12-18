//! SIR interpreter. Runs `comptime` code and tests, and serves as the
//! reference semantics the native backend is checked against.
//!
//! Values are reference counted and copied on write (`Rc::make_mut`), which
//! is exactly the value semantics of the language. Integer arithmetic is
//! checked against the width of its static type.

use std::cell::RefCell;
use std::fmt::Write;
use std::collections::HashMap;
use std::rc::Rc;

use crate::sir::{BinOp, Const, Func, FuncId, Inst, Program, Term, UnOp, Value, ValueDef};
use crate::tyctx::TyCtx;
use crate::types::{AdtKind, Builtin, FloatTy, IntTy, Ty, TyId};

#[derive(Clone, Debug)]
pub enum Val {
    Int(i128),
    Float(f64),
    Bool(bool),
    Char(char),
    Str(Rc<str>),
    Unit,
    /// Tuples and structs.
    Agg(Rc<Vec<Val>>),
    Variant(u32, Rc<Vec<Val>>),
    Closure(FuncId, Rc<Vec<Val>>),
    List(Rc<Vec<Val>>),
    Range(i128, i128),
}

impl Val {
    /// The value of a constant.
    pub fn from_const(c: &Const) -> Val {
        match c {
            Const::Int(i) => Val::Int(*i),
            Const::Float(x) => Val::Float(*x),
            Const::Bool(b) => Val::Bool(*b),
            Const::Char(c) => Val::Char(*c),
            Const::Str(s) => Val::Str(Rc::from(s.as_str())),
            Const::Unit => Val::Unit,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Trap {
    pub msg: String,
    /// Function names from the innermost frame outwards.
    pub trace: Vec<String>,
}

type R<T> = Result<T, Trap>;

fn trap<T>(msg: impl Into<String>) -> R<T> {
    Err(Trap { msg: msg.into(), trace: vec![] })
}

pub struct Interp<'p> {
    prog: &'p Program,
    cx: &'p TyCtx,
    depth: u32,
    /// Calls deep the interpreter goes before it stops with a trap.
    pub max_depth: u32,
    /// Remaining instruction budget (guards `comptime` against runaway loops).
    pub fuel: u64,
    /// Output of `io.print`; written to stdout when `echo` is set.
    pub out: Rc<RefCell<String>>,
    pub echo: bool,
    /// Shadow reference counts, checking the `dup`/`drop` instructions (see `Shadow`).
    pub rc: Option<Shadow>,
    /// What `env.args()` returns.
    pub args: Vec<String>,
    /// Set while running `comptime` code: effects trap.
    pub pure: bool,
    /// The words of the memo tables of `opt` (`memo.load`, `memo.store`), by address; absent is zero.
    memo: HashMap<i128, i128>,
    /// Memory reached through `Ptr`.
    mem: Memory,
    /// The word the scheduler of `std.task` keeps its state in (`task.sys_global`).
    global: i128,
    /// Values moved into words (`task.sys_box`): word `k` is slot `k - 1`; freed slots are reused.
    boxes: Vec<Val>,
    free_boxes: Vec<usize>,
    /// Failures of tasks, kept for whoever joins them (`task.sys_try_step`, `task.sys_rethrow`).
    failures: Vec<(i128, Trap)>,
    /// Per function (by address): mutating builtins whose receiver dies there.
    kills: HashMap<usize, Rc<(Vec<u32>, Vec<u32>)>>,
    /// The receiver taken out of its slot for the builtin about to run.
    taken: Vec<(usize, Val)>,
}

/// Raw memory for `Ptr` in the interpreter: separate blocks with gaps
/// between them, so out-of-bounds access, use after free and double free trap.
#[derive(Default)]
struct Memory {
    /// (address, bytes, live), by increasing address.
    blocks: Vec<(u64, Vec<u8>, bool)>,
}

impl Memory {
    const BASE: u64 = 0x1_0000;

    fn alloc(&mut self, size: usize) -> u64 {
        let at = self.blocks.last().map_or(Self::BASE, |(a, b, _)| (a + b.len() as u64 + 16).next_multiple_of(16));
        self.blocks.push((at, vec![0; size], true));
        at
    }

    fn free(&mut self, at: u64) -> R<()> {
        match self.blocks.binary_search_by_key(&at, |b| b.0) {
            Ok(i) if self.blocks[i].2 => {
                self.blocks[i].2 = false;
                Ok(())
            }
            Ok(_) => trap("double free"),
            Err(_) => trap(format!("free of {at:#x}, which `alloc` did not return")),
        }
    }

    /// The live bytes `at..at + len`.
    fn bytes(&mut self, at: u64, len: usize) -> R<&mut [u8]> {
        let i = self.blocks.partition_point(|b| b.0 <= at);
        if let Some((base, bytes, live)) = i.checked_sub(1).map(|i| &mut self.blocks[i])
            && at + len as u64 <= *base + bytes.len() as u64
        {
            if !*live {
                return trap(format!("use of freed memory at {at:#x}"));
            }
            let o = (at - *base) as usize;
            return Ok(&mut bytes[o..o + len]);
        }
        trap(format!("invalid memory access at {at:#x}"))
    }
}

/// Explicit reference counts tracked next to the interpreter's own `Rc`s.
///
/// Every heap object created by the program gets a count of 1; `dup` and
/// `drop` adjust it; a count of zero frees the object and releases its
/// children. Using a freed object, freeing twice, and objects still alive at
/// the end are reported. Objects are kept alive in `keep` so their addresses
/// (the identities) are never reused during a run.
#[derive(Default)]
pub struct Shadow {
    counts: std::collections::HashMap<usize, (i64, bool)>,
    immortal: std::collections::HashSet<usize>,
    keep: Vec<Val>,
    pub errors: Vec<String>,
}

/// Identity of a tracked heap object. Payload-less variants and literals are not tracked.
fn ident(v: &Val) -> Option<usize> {
    match v {
        Val::Agg(xs) => Some(Rc::as_ptr(xs) as *const u8 as usize),
        Val::Variant(_, xs) if !xs.is_empty() => Some(Rc::as_ptr(xs) as *const u8 as usize),
        Val::List(xs) => Some(Rc::as_ptr(xs) as *const u8 as usize),
        Val::Closure(_, xs) => Some(Rc::as_ptr(xs) as *const u8 as usize),
        Val::Str(s) => Some(Rc::as_ptr(s) as *const u8 as usize),
        _ => None,
    }
}

fn children(v: &Val) -> Vec<Val> {
    match v {
        Val::Agg(xs) | Val::Variant(_, xs) | Val::List(xs) | Val::Closure(_, xs) => xs.as_ref().clone(),
        _ => vec![],
    }
}

impl Shadow {
    fn alive(&self, v: &Val) -> Option<bool> {
        let id = ident(v)?;
        if self.immortal.contains(&id) {
            return None;
        }
        self.counts.get(&id).map(|c| c.1)
    }

    /// A new object owning +1 on each child (`dup_children`) or taking over the children's references.
    fn adopt(&mut self, v: &Val, dup_children: bool) {
        let Some(id) = ident(v) else { return };
        if self.immortal.contains(&id) {
            return;
        }
        match self.counts.get_mut(&id) {
            Some((c, true)) => *c += 1,
            Some((_, false)) => self.errors.push(format!("use after free: {v:?}")),
            None => {
                self.counts.insert(id, (1, true));
                self.keep.push(v.clone());
                for c in children(v) {
                    match self.alive(&c) {
                        Some(true) if dup_children => self.dup(&c),
                        Some(true) => {}
                        Some(false) => self.errors.push(format!("use after free: {c:?}")),
                        None => self.adopt(&c, true),
                    }
                }
            }
        }
    }

    fn dup(&mut self, v: &Val) {
        let Some(id) = ident(v) else { return };
        match self.counts.get_mut(&id) {
            Some((c, true)) => *c += 1,
            Some((_, false)) => self.errors.push(format!("dup after free: {v:?}")),
            None => {}
        }
    }

    pub fn release(&mut self, v: &Val) {
        let Some(id) = ident(v) else { return };
        match self.counts.get_mut(&id) {
            Some((c, true)) => {
                *c -= 1;
                if *c == 0 {
                    self.counts.get_mut(&id).unwrap().1 = false;
                    for ch in children(v) {
                        self.release(&ch);
                    }
                }
            }
            Some((_, false)) => self.errors.push(format!("double free: {v:?}")),
            None => {}
        }
    }

    /// The object was handed over unchanged to a replacement (copy-on-write in place).
    fn retire(&mut self, v: &Val) {
        if let Some(id) = ident(v)
            && let Some(e) = self.counts.get_mut(&id)
        {
            e.1 = false;
        }
    }

    pub fn live(&self) -> usize {
        self.counts.values().filter(|(c, alive)| *alive && *c > 0).count()
    }
}

const MAX_DEPTH: u32 = 10_000;

impl<'p> Interp<'p> {
    pub fn new(prog: &'p Program, cx: &'p TyCtx) -> Self {
        Interp { prog, cx, depth: 0, max_depth: MAX_DEPTH, fuel: u64::MAX, out: Rc::new(RefCell::new(String::new())), echo: false, rc: None, args: vec![], pure: false, memo: HashMap::new(), mem: Memory::default(), global: 0, boxes: vec![], free_boxes: vec![], failures: vec![], kills: HashMap::new(), taken: vec![] }
    }

    pub fn call(&mut self, fid: FuncId, args: Vec<Val>) -> R<Val> {
        if self.depth >= self.max_depth {
            return trap("stack overflow: recursion too deep");
        }
        self.depth += 1;
        let f = self.prog.func(fid);
        let r = self.run(f, args);
        self.depth -= 1;
        r.map_err(|mut t| {
            if !crate::sir::hidden_in_traces(&f.name) {
                t.trace.push(f.name.clone());
            }
            t
        })
    }

    fn run(&mut self, f: &'p Func, args: Vec<Val>) -> R<Val> {
        let mut vals: Vec<Val> = vec![Val::Unit; f.values.len()];
        // Without shadow counts, a list updated in place must not be shared: an argument
        // that nothing reads afterwards is handed over to the call instead of copied.
        let kills = if self.rc.is_none() {
            self.kills.entry(f as *const Func as usize).or_insert_with(|| Rc::new(f.dead_args())).clone()
        } else {
            Rc::new((vec![], vec![]))
        };
        let mut block = f.entry();
        let mut incoming = args;
        loop {
            let b = f.block(block);
            for (p, v) in b.params.iter().zip(incoming.drain(..)) {
                vals[p.0 as usize] = v;
            }
            for &v in &b.insts {
                if self.fuel == 0 {
                    return trap("evaluation budget exhausted");
                }
                self.fuel -= 1;
                let ValueDef::Inst(inst) = &f.values[v.0 as usize].def else { continue };
                if self.rc.is_some() {
                    self.rc_before(f, inst, &vals);
                }
                if let Some(&mask) = kills.0.get(v.0 as usize)
                    && mask != 0
                    && matches!(inst, Inst::Builtin(..) | Inst::Call(..) | Inst::TupleGet(..) | Inst::Field(..) | Inst::SetField(..) | Inst::PutField(..))
                {
                    for (k, x) in inst.uses().iter().enumerate().take(32) {
                        if mask >> k & 1 == 1 {
                            self.taken.push((k, std::mem::replace(&mut vals[x.0 as usize], Val::Unit)));
                        }
                    }
                }
                // `take_field` takes the reference over (the struct gives the field up until `put_field`),
                // so the field is not shared with it, as natively.
                if self.rc.is_none()
                    && let Inst::TakeField(x, i) = inst
                    && let Val::Agg(xs) = &mut vals[x.0 as usize]
                {
                    let field = std::mem::replace(&mut Rc::make_mut(xs)[*i as usize], Val::Unit);
                    vals[v.0 as usize] = field;
                    continue;
                }
                let r = self.inst(f, inst, v, &vals)?;
                if self.rc.is_some() {
                    self.rc_after(f, inst, v, &r, &vals);
                } else if let Inst::Drop(x) | Inst::Reuse(x, ..) = inst {
                    // Its last use: letting go of it keeps what it shared unique.
                    vals[x.0 as usize] = Val::Unit;
                }
                vals[v.0 as usize] = r;
            }
            let tmask = kills.1.get(block.0 as usize).copied().unwrap_or(0);
            // Arguments of the jump that nothing reads afterwards move instead of being copied.
            let pass = |args: &[Value], offset: usize, vals: &mut Vec<Val>| -> Vec<Val> {
                args.iter().enumerate().map(|(k, x)| if offset + k < 32 && tmask >> (offset + k) & 1 == 1 { std::mem::replace(&mut vals[x.0 as usize], Val::Unit) } else { vals[x.0 as usize].clone() }).collect()
            };
            let get = |x: &Value| vals[x.0 as usize].clone();
            match b.term.as_ref().expect("verified SIR") {
                Term::Jump(t, a) => {
                    incoming = pass(a, 0, &mut vals);
                    block = *t;
                }
                Term::Branch(c, t, ta, e, ea) => {
                    let Val::Bool(c) = get(c) else { return trap("branch on a non-boolean") };
                    incoming = if c { pass(ta, 1, &mut vals) } else { pass(ea, 1 + ta.len(), &mut vals) };
                    block = if c { *t } else { *e };
                }
                Term::Switch(v, cases, d) => {
                    let Val::Int(k) = get(v) else { return trap("switch on a non-integer") };
                    block = cases.iter().find(|(c, _)| *c as i128 == k).map(|(_, b)| *b).unwrap_or(*d);
                }
                Term::Return(v) => return Ok(get(v)),
                Term::Trap(m, _) => return trap(m.clone()),
                Term::Unreachable => return trap("entered unreachable code"),
            }
        }
    }

    /// `x.to[T]()`: integers must fit; floats truncate toward zero and must fit.
    fn convert(&self, v: &Val, to: TyId) -> R<Val> {
        let shown = || self.cx.show(to);
        Ok(match (v, self.cx.get(to)) {
            (Val::Int(i), Ty::Float(FloatTy::F32)) => Val::Float(*i as f32 as f64),
            (Val::Int(i), Ty::Float(_)) => Val::Float(*i as f64),
            (Val::Float(x), Ty::Float(FloatTy::F32)) => Val::Float(*x as f32 as f64),
            (Val::Float(x), Ty::Float(_)) => Val::Float(*x),
            (Val::Int(i), Ty::Int(it)) => {
                let (lo, hi) = int_bounds(*it);
                if *i < lo || *i > hi {
                    return trap(format!("{i} does not fit in {}", shown()));
                }
                Val::Int(*i)
            }
            (Val::Float(x), Ty::Int(it)) => {
                let (lo, hi) = int_bounds(*it);
                let t = x.trunc();
                if !t.is_finite() || t < lo as f64 || t > hi as f64 {
                    return trap(format!("{x} does not fit in {}", shown()));
                }
                Val::Int(t as i128)
            }
            _ => return trap(format!("cannot convert to {}", shown())),
        })
    }

    /// Size of a value stored through a pointer.
    fn scalar(&self, t: TyId) -> R<u32> {
        match self.cx.mem_size(t) {
            Some(n) => Ok(n),
            None => trap(format!("`{}` cannot be stored through a pointer; use a number, `Bool`, `Char`, `Ptr` or a `@layout(c)` struct", self.cx.show(t))),
        }
    }

    /// Size of the values a `Ptr[T]` points to.
    fn ptr_target(&self, ptr: TyId) -> R<u32> {
        match self.cx.get(ptr) {
            Ty::Builtin(Builtin::Ptr, args) => self.scalar(args[0]),
            _ => trap("expected a pointer"),
        }
    }

    fn decode(&self, b: &[u8], t: TyId) -> Val {
        if let Some(l) = self.cx.c_layout(t) {
            let fields = l.fields.iter().map(|&(at, ft)| self.decode(&b[at as usize..(at + self.cx.scalar_size(ft).unwrap()) as usize], ft)).collect();
            return Val::Agg(Rc::new(fields));
        }
        let mut w = [0u8; 8];
        w[..b.len()].copy_from_slice(b);
        let raw = u64::from_le_bytes(w);
        match self.cx.get(t) {
            Ty::Int(i) if i.signed() => {
                let shift = 64 - i.bits();
                Val::Int((((raw << shift) as i64) >> shift) as i128)
            }
            Ty::Float(FloatTy::F32) => Val::Float(f32::from_bits(raw as u32) as f64),
            Ty::Float(_) => Val::Float(f64::from_bits(raw)),
            Ty::Bool => Val::Bool(raw != 0),
            Ty::Char => Val::Char(char::from_u32(raw as u32).unwrap_or(char::REPLACEMENT_CHARACTER)),
            _ => Val::Int(raw as i128),
        }
    }

    /// The bytes of a value in raw memory.
    fn encode(&self, v: &Val, t: TyId) -> Vec<u8> {
        match (self.cx.c_layout(t), v) {
            (Some(l), Val::Agg(fs)) => {
                let mut out = vec![0; l.size as usize];
                for (&(at, ft), f) in l.fields.iter().zip(fs.iter()) {
                    let b = self.encode(f, ft);
                    out[at as usize..at as usize + b.len()].copy_from_slice(&b);
                }
                out
            }
            _ => encode(v, self.cx.scalar_size(t).unwrap_or(8)),
        }
    }

    fn int_ty(&self, t: TyId) -> Option<IntTy> {
        match self.cx.get(t) {
            Ty::Int(i) => Some(*i),
            _ => None,
        }
    }

    fn inst(&mut self, f: &'p Func, inst: &Inst, me: Value, vals: &[Val]) -> R<Val> {
        let get = |x: &Value| vals[x.0 as usize].clone();
        let ty = f.ty(me);
        Ok(match inst {
            Inst::Const(c) => match c {
                Const::Int(i) => Val::Int(*i),
                Const::Float(x) => Val::Float(*x),
                Const::Bool(b) => Val::Bool(*b),
                Const::Char(c) => Val::Char(*c),
                Const::Str(s) => Val::Str(Rc::from(s.as_str())),
                Const::Unit => Val::Unit,
            },
            Inst::Bin(op, a, b) => {
                let it = self.int_ty(f.ty(*a));
                bin(*op, get(a), get(b), it)?
            }
            Inst::Un(op, a) => match (op, get(a)) {
                (UnOp::Neg, Val::Int(x)) => fit(-x, self.int_ty(ty))?,
                (UnOp::Neg, Val::Float(x)) => Val::Float(-x),
                (UnOp::Not, Val::Bool(b)) => Val::Bool(!b),
                (UnOp::BitNot, Val::Int(x)) => match self.int_ty(ty) {
                    Some(i) if !i.signed() => Val::Int(!x & ((1i128 << i.bits()) - 1)),
                    _ => Val::Int(!x),
                },
                (op, v) => return trap(format!("cannot apply {op:?} to {v:?}")),
            },
            Inst::Call(fid, args) => {
                let mut av: Vec<Val> = args.iter().map(get).collect();
                for (k, t) in self.taken.drain(..) {
                    av[k] = t;
                }
                self.call(*fid, av)?
            }
            Inst::CallIndirect(c, args) => {
                let c = get(c);
                self.call_closure(&c, args.iter().map(get).collect())?
            }
            Inst::CallExtern(n, _) => return trap(format!("foreign function `{n}` cannot run in the interpreter")),
            Inst::Asm(..) => return trap("inline `asm` runs only in native code (`siq build`)"),
            Inst::Builtin(name, args) => {
                let arg_tys: Vec<TyId> = args.iter().map(|a| f.ty(*a)).collect();
                let mut av: Vec<Val> = args.iter().map(get).collect();
                for (k, t) in self.taken.drain(..) {
                    av[k] = t;
                }
                self.builtin(name, av, &arg_tys, ty)?
            }
            Inst::Tuple(xs) | Inst::Struct(_, xs) => Val::Agg(Rc::new(xs.iter().map(get).collect())),
            Inst::TupleGet(v, i) | Inst::Field(v, i) | Inst::TakeField(v, i) => {
                // A dying aggregate gives its field away when nobody else holds it.
                let agg = match self.taken.pop() {
                    Some((_, t)) => t,
                    None => get(v),
                };
                match agg {
                    Val::Agg(xs) => match Rc::try_unwrap(xs) {
                        Ok(mut fields) => fields.swap_remove(*i as usize),
                        Err(xs) => xs[*i as usize].clone(),
                    },
                    other => return trap(format!("field access on {other:?}")),
                }
            }
            Inst::SetField(v, i, x) | Inst::PutField(v, i, x) => {
                // A dying struct (and value) are handed over, so a unique struct is updated in place.
                let (mut agg, mut val) = (None, None);
                for (k, t) in self.taken.drain(..) {
                    if k == 0 { agg = Some(t) } else { val = Some(t) }
                }
                match agg.unwrap_or_else(|| get(v)) {
                    Val::Agg(mut xs) => {
                        if self.rc.is_some() {
                            // Fresh identity, so the shadow can model copy-on-write explicitly.
                            xs = Rc::new(xs.as_ref().clone());
                        }
                        Rc::make_mut(&mut xs)[*i as usize] = val.unwrap_or_else(|| get(x));
                        Val::Agg(xs)
                    }
                    other => return trap(format!("field update on {other:?}")),
                }
            }
            Inst::Variant(_, i, xs) | Inst::Reuse(_, _, i, xs) => Val::Variant(*i, Rc::new(xs.iter().map(get).collect())),
            Inst::Tag(v) => match get(v) {
                Val::Variant(t, _) => Val::Int(t as i128),
                other => return trap(format!("tag of {other:?}")),
            },
            Inst::VariantField(v, _, i) | Inst::TakeVariantField(v, _, i) => match get(v) {
                Val::Variant(_, xs) => xs[*i as usize].clone(),
                other => return trap(format!("variant field of {other:?}")),
            },
            Inst::Closure(fid, caps) => Val::Closure(*fid, Rc::new(caps.iter().map(get).collect())),
            // Memory is managed by `Rc` here; explicit counts are checked by `rc_check` mode.
            Inst::Dup(_) | Inst::Drop(_) => Val::Unit,
        })
    }

    fn heap(&self, f: &Func, v: Value) -> bool {
        crate::rc::is_heap(self.cx, f.ty(v))
    }

    fn rc_before(&mut self, f: &Func, inst: &Inst, vals: &[Val]) {
        let operands: Vec<Value> = inst.uses();
        let sh = self.rc.as_mut().unwrap();
        for o in operands {
            let v = &vals[o.0 as usize];
            if sh.alive(v) == Some(false) {
                sh.errors.push(format!("{}: use after free of v{}", f.name, o.0));
            }
        }
    }

    fn rc_after(&mut self, f: &Func, inst: &Inst, me: Value, r: &Val, vals: &[Val]) {
        let heap_result = self.heap(f, me);
        let get = |x: &Value| vals[x.0 as usize].clone();
        let sh = self.rc.as_mut().unwrap();
        match inst {
            Inst::Dup(x) => sh.dup(&get(x)),
            Inst::Drop(x) => sh.release(&get(x)),
            Inst::Const(Const::Str(_)) => {
                if let Some(id) = ident(r) {
                    sh.immortal.insert(id);
                    sh.keep.push(r.clone());
                }
            }
            // Constructors take over their operands' references.
            Inst::Struct(..) | Inst::Tuple(..) | Inst::Variant(..) | Inst::Closure(..) => sh.adopt(r, false),
            // A frame built where the old one was: as if the old one were released (its fields were
            // taken with new references) and a new one built.
            Inst::Reuse(old, ..) => {
                sh.adopt(r, false);
                sh.release(&get(old));
            }
            Inst::Builtin(n, _) if n == "list" => sh.adopt(r, false),
            Inst::SetField(v, i, _) | Inst::PutField(v, i, _) => {
                let old = get(v);
                let Val::Agg(old_xs) = &old else { return };
                let id = ident(&old).unwrap();
                let count = sh.counts.get(&id).map(|c| c.0).unwrap_or(1);
                if count == 1 {
                    // Unique: updated in place. The replaced child is released.
                    sh.retire(&old);
                    sh.counts.insert(ident(r).unwrap(), (1, true));
                    sh.keep.push(r.clone());
                    sh.release(&old_xs[*i as usize]);
                } else {
                    // Shared: copied. The copy holds +1 on every child but the new one.
                    sh.release(&old);
                    sh.counts.insert(ident(r).unwrap(), (1, true));
                    sh.keep.push(r.clone());
                    for (k, c) in children(r).iter().enumerate() {
                        if k != *i as usize {
                            sh.dup(c);
                        }
                    }
                }
            }
            // Loads return owned references.
            Inst::Field(..) | Inst::TakeField(..) | Inst::TupleGet(..) | Inst::VariantField(..) | Inst::TakeVariantField(..) => {
                if heap_result {
                    sh.adopt(r, true);
                }
            }
            Inst::Call(..) | Inst::CallIndirect(..) => {
                if heap_result && sh.alive(r).is_none() {
                    sh.adopt(r, true);
                }
            }
            // A word holds a reference without counting it: moving it in and out changes nothing.
            Inst::Builtin(n, _) if n == "task.sys_box" || n == "task.sys_unbox" => {}
            Inst::Builtin(n, args) => {
                if heap_result {
                    sh.adopt(r, true);
                }
                // Library operations that take over their receiver release it.
                if n == "index_set" || (n.contains('.') && n.rsplit('.').next().is_some_and(|m| crate::lower::MUTATING_BUILTINS.contains(&m))) {
                    sh.release(&get(&args[0]));
                }
            }
            _ => {}
        }
    }

    pub fn call_closure(&mut self, c: &Val, args: Vec<Val>) -> R<Val> {
        let Val::Closure(fid, caps) = c else { return trap("call of a non-function value") };
        let mut all: Vec<Val> = caps.as_ref().clone();
        all.extend(args);
        self.call(*fid, all)
    }

    // ------------------------------------------------------------ library

    fn builtin(&mut self, name: &str, mut a: Vec<Val>, tys: &[TyId], ret: TyId) -> R<Val> {
        if self.pure && matches!(name.split('.').next(), Some("io" | "env" | "fs" | "time" | "task" | "net" | "proc" | "rand")) {
            return trap(format!("`comptime` code must be pure, but it called `{name}`"));
        }
        let unit_pair = |x: Val, recv: Val| Val::Agg(Rc::new(vec![x, recv]));
        if let Some((ty, op)) = name.split_once('.')
            && let Some(&(_, lane, _)) = crate::types::VECTORS.iter().find(|v| v.0 == ty)
        {
            return vector_op(lane, op, a);
        }
        Ok(match name {
            "list" => Val::List(Rc::new(a)),
            "Int.trailing_zeros" => Val::Int((int(&a[0])? as i64).trailing_zeros() as i128),
            "concat" => {
                let mut s = String::new();
                for v in &a {
                    if let Val::Str(x) = v {
                        s.push_str(x);
                    }
                }
                Val::Str(Rc::from(s))
            }
            "show" | "Show.show" => Val::Str(Rc::from(self.show(&a[0], tys[0]))),
            "eq" | "Eq.eq" => Val::Bool(cmp_vals(&a[0], &a[1]) == std::cmp::Ordering::Equal),
            "cmp" => Val::Int(match cmp_vals(&a[0], &a[1]) {
                std::cmp::Ordering::Less => 0,
                std::cmp::Ordering::Equal => 1,
                std::cmp::Ordering::Greater => 2,
            }),
            "Ord.cmp" => Val::Variant((cmp_vals(&a[0], &a[1]) as i8 + 1) as u32, Rc::new(vec![])),
            "Clone.clone" => a.swap_remove(0),
            "Default.default" => self.default_of(ret)?,
            "Hash.hash" => Val::Int(hash(&a[0]) as i128),
            // The tables `opt` gives pure recursive functions: the address of a table is made from its number.
            n if n.starts_with("memo.table.") => Val::Int((n.split('.').nth(2).and_then(|x| x.parse::<i128>().ok()).unwrap_or(0) + 1) << 32),
            "memo.load" => Val::Int(*self.memo.get(&int(&a[0])?).unwrap_or(&0)),
            "memo.store" => {
                let at = int(&a[0])?;
                let v = int(&a[1])?;
                self.memo.insert(at, v);
                Val::Unit
            }
            "panic" => {
                let msg = match &a[0] {
                    Val::Str(s) => s.to_string(),
                    v => format!("{v:?}"),
                };
                return trap(msg);
            }
            "io.print" => {
                let s = match &a[0] {
                    Val::Str(s) => s.to_string(),
                    v => self.show(v, tys[0]),
                };
                if self.echo {
                    println!("{s}");
                }
                let mut out = self.out.borrow_mut();
                out.push_str(&s);
                out.push('\n');
                Val::Unit
            }
            "io.eprint" => {
                let s = match &a[0] {
                    Val::Str(s) => s.to_string(),
                    v => self.show(v, tys[0]),
                };
                if self.echo {
                    eprintln!("{s}");
                }
                Val::Unit
            }
            "range" => Val::Range(int(&a[0])?, int(&a[1])?),
            "range_inclusive" => Val::Range(int(&a[0])?, int(&a[1])? + 1),
            "len" | "List.len" | "Str.len" | "Range.len" => Val::Int(len(&a[0])?),
            "index" | "index_unchecked" => index(&a[0], &a[1])?,
            "index_set" => match (a.remove(0), int(&a[0])?, a.pop().unwrap()) {
                (Val::List(mut xs), i, v) => {
                    // A lane of an `F32x4` holds a 32-bit float.
                    let v = match v {
                        Val::Float(x) if self.cx.vector(ret) == Some(crate::types::Lane::F32) => Val::Float(x as f32 as f64),
                        v => v,
                    };
                    let n = xs.len();
                    *Rc::make_mut(&mut xs).get_mut(i as usize).ok_or_else(|| oob(i, n))? = v;
                    Val::List(xs)
                }
                (other, ..) => return trap(format!("cannot index-assign into {other:?}")),
            },
            "slice" => {
                let (lo, hi) = (int(&a[1])?, int(&a[2])?);
                let n = len(&a[0])?;
                if lo < 0 || lo > hi || hi > n {
                    return trap(format!("slice {lo}..{hi} out of bounds for length {n}"));
                }
                let (lo, hi) = (lo as usize, hi as usize);
                match &a[0] {
                    Val::List(xs) => Val::List(Rc::new(xs[lo..hi].to_vec())),
                    Val::Str(s) => Val::Str(Rc::from(s.chars().skip(lo).take(hi - lo).collect::<String>())),
                    _ => return trap("unsupported slice"),
                }
            }
            "List.push" => {
                let v = a.pop().unwrap();
                let Val::List(mut xs) = a.swap_remove(0) else { return trap("push on a non-list") };
                Rc::make_mut(&mut xs).push(v);
                Val::List(xs)
            }
            "List.set" => {
                let Val::List(mut xs) = a.remove(0) else { return trap("expected a list") };
                let i = int(&a[0])?;
                let n = xs.len();
                if i < 0 || i as usize >= n {
                    return Err(oob(i, n));
                }
                Rc::make_mut(&mut xs)[i as usize] = a.pop().unwrap();
                Val::List(xs)
            }
            "List.insert" | "List.remove" => {
                let Val::List(mut xs) = a.remove(0) else { return trap("expected a list") };
                let i = int(&a[0])?;
                let n = xs.len();
                let v = Rc::make_mut(&mut xs);
                let out = match name {
                    "List.insert" => {
                        if i < 0 || i as usize > n {
                            return Err(oob(i, n));
                        }
                        v.insert(i as usize, a[1].clone());
                        Val::Unit
                    }
                    _ if i < 0 || i as usize >= n => return Err(oob(i, n)),
                    _ => v.remove(i as usize),
                };
                unit_pair(out, Val::List(xs))
            }
            "List.is_empty" => Val::Bool(len(&a[0])? == 0),
            // `t + xs[lo] + ... + xs[len - 1]`, one at a time (a loop the optimizer replaced).
            "List.sum_from" => {
                let Val::List(xs) = &a[0] else { return trap("sum on a non-list") };
                let mut acc = a[2].clone();
                for x in xs.iter().skip(int(&a[1])?.max(0) as usize) {
                    acc = bin(BinOp::Add, acc, x.clone(), Some(IntTy::I64))?;
                }
                acc
            }
            "List.sum" => {
                let Val::List(xs) = &a[0] else { return trap("sum on a non-list") };
                let it = self.int_ty(ret);
                let mut acc = if matches!(self.cx.get(ret), Ty::Float(_)) { Val::Float(0.0) } else { Val::Int(0) };
                for x in xs.iter() {
                    acc = bin(BinOp::Add, acc, x.clone(), it)?;
                }
                acc
            }
            "fs.sys_read" => {
                let (status, t) = sys_status(std::fs::read_to_string(text(&a[0])?));
                Val::Agg(Rc::new(vec![status, Val::Str(Rc::from(t.unwrap_or_default()))]))
            }
            "fs.sys_write" => {
                use std::io::Write;
                let (path, body) = (text(&a[0])?, text(&a[1])?);
                let r = if matches!(a[2], Val::Bool(true)) {
                    std::fs::OpenOptions::new().append(true).create(true).open(path).and_then(|mut f| f.write_all(body.as_bytes()))
                } else {
                    std::fs::write(path, body)
                };
                sys_status(r).0
            }
            "fs.exists" => Val::Bool(std::path::Path::new(text(&a[0])?).exists()),
            "fs.sys_remove" => {
                let p = std::path::Path::new(text(&a[0])?);
                sys_status(if p.is_dir() { std::fs::remove_dir(p) } else { std::fs::remove_file(p) }).0
            }
            "fs.sys_create_dir" => sys_status(std::fs::create_dir_all(text(&a[0])?)).0,
            "fs.sys_list_dir" => {
                let r = std::fs::read_dir(text(&a[0])?).and_then(|d| d.map(|e| e.map(|e| Val::Str(Rc::from(e.file_name().to_string_lossy().as_ref())))).collect::<std::io::Result<Vec<_>>>());
                let (status, names) = sys_status(r);
                Val::Agg(Rc::new(vec![status, Val::List(Rc::new(names.unwrap_or_default()))]))
            }
            "List.with_capacity" => Val::List(Rc::new(Vec::with_capacity(int(&a[0])?.clamp(0, 1 << 20) as usize))),
            "List.zeros" => Val::List(Rc::new(vec![Val::Int(0); int(&a[0])?.max(0) as usize])),
            n if n.ends_with(".to") => self.convert(&a[0], ret)?,
            n if n.ends_with(".wrap_add") || n.ends_with(".wrap_sub") || n.ends_with(".wrap_mul") => {
                let (x, y) = (int(&a[0])?, int(&a[1])?);
                let r = match &n[n.len() - 3..] {
                    "add" => x.wrapping_add(y),
                    "sub" => x.wrapping_sub(y),
                    _ => x.wrapping_mul(y),
                };
                Val::Int(wrap_to(r, self.int_ty(ret).unwrap_or(IntTy::I64)))
            }
            "task.sys_global" => Val::Int(self.global),
            "task.sys_set_global" => {
                self.global = int(&a[0])?;
                Val::Unit
            }
            "task.sys_box" => {
                let v = a.swap_remove(0);
                let k = match self.free_boxes.pop() {
                    Some(k) => {
                        self.boxes[k] = v;
                        k
                    }
                    None => {
                        self.boxes.push(v);
                        self.boxes.len() - 1
                    }
                };
                Val::Int(k as i128 + 1)
            }
            "task.sys_unbox" => {
                let k = int(&a[0])? as usize;
                if k == 0 || k > self.boxes.len() {
                    return trap("unbox of an empty word");
                }
                self.free_boxes.push(k - 1);
                std::mem::replace(&mut self.boxes[k - 1], Val::Unit)
            }
            "task.sys_try_step" => {
                let id = int(&a[3])?;
                let (step, w, turn) = (a[0].clone(), a[1].clone(), a[2].clone());
                match self.call_closure(&step, vec![w, turn]) {
                    Ok(r) => r,
                    Err(t) => {
                        self.failures.push((id, t));
                        Val::Int(-1)
                    }
                }
            }
            "task.sys_rethrow" => {
                let id = int(&a[0])?;
                return match self.failures.iter().position(|(k, _)| *k == id) {
                    Some(i) => Err(self.failures.remove(i).1),
                    None => trap("a task failed"),
                };
            }
            "task.sys_fail" => return trap(text(&a[0])?.to_string()),
            "task.sys_poll" => {
                let Val::List(xs) = &a[0] else { return trap("expected a list") };
                let entries = xs.iter().map(int).collect::<R<Vec<_>>>()?;
                Val::List(Rc::new(crate::netio::poll(&entries, int(&a[1])?).into_iter().map(Val::Int).collect()))
            }
            "net.sys_connect" => Val::Int(crate::netio::connect(&bytes_of(&a[0])?)),
            "net.sys_connected" => Val::Int(crate::netio::connected(int(&a[0])?)),
            "net.sys_listen" => Val::Int(crate::netio::listen(&bytes_of(&a[0])?)),
            "net.sys_accept" => Val::Int(crate::netio::accept(int(&a[0])?)),
            "net.sys_udp" => Val::Int(crate::netio::udp(&bytes_of(&a[0])?, &bytes_of(&a[1])?)),
            "net.sys_dns" => {
                let (st, servers) = crate::netio::dns();
                Val::Agg(Rc::new(vec![Val::Int(st), Val::List(Rc::new(servers.into_iter().map(|s| Val::Str(Rc::from(s))).collect()))]))
            }
            "net.sys_random" => Val::List(Rc::new(crate::netio::random(int(&a[0])?.max(0) as usize).into_iter().map(|x| Val::Int(x as i128)).collect())),
            "net.sys_wall" => Val::Int(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos() as i128)),
            "net.sys_roots" => {
                let (st, certs) = crate::netio::roots();
                let certs = certs.into_iter().map(|c| Val::List(Rc::new(c.into_iter().map(|x| Val::Int(x as i128)).collect()))).collect();
                Val::Agg(Rc::new(vec![Val::Int(st), Val::List(Rc::new(certs))]))
            }
            "net.sys_read_bytes" => {
                let (n, b) = crate::netio::read_bytes(int(&a[0])?, int(&a[1])?);
                Val::Agg(Rc::new(vec![Val::Int(n), Val::List(Rc::new(b.into_iter().map(|x| Val::Int(x as i128)).collect()))]))
            }
            "net.sys_write_bytes" => Val::Int(crate::netio::write_bytes(int(&a[0])?, &bytes_of(&a[1])?, int(&a[2])?)),
            "net.sys_read" | "net.sys_file" => {
                let (n, s) = match name {
                    "net.sys_read" => crate::netio::read(int(&a[0])?, int(&a[1])?),
                    _ => match sys_status(std::fs::read_to_string(text(&a[0])?)) {
                        (Val::Int(st), t) => (st, t.unwrap_or_default()),
                        _ => unreachable!(),
                    },
                };
                Val::Agg(Rc::new(vec![Val::Int(n), Val::Str(Rc::from(s))]))
            }
            "net.sys_write" => Val::Int(crate::netio::write_bytes(int(&a[0])?, text(&a[1])?.as_bytes(), int(&a[2])?)),
            "net.sys_close" => {
                crate::netio::close(int(&a[0])?);
                Val::Unit
            }
            "net.sys_shutdown" => {
                crate::netio::shutdown(int(&a[0])?);
                Val::Unit
            }
            "net.sys_wait" => Val::Int(crate::netio::wait(int(&a[0])?, matches!(a[1], Val::Bool(true)), int(&a[2])?)),
            "net.sys_port" => Val::Int(crate::netio::port(int(&a[0])?)),
            "net.sys_resolve" => {
                let (st, ips) = crate::netio::resolve(text(&a[0])?);
                Val::Agg(Rc::new(vec![Val::Int(st), Val::List(Rc::new(ips.into_iter().map(Val::Int).collect()))]))
            }
            "time.sys_monotonic" | "task.sys_now" => {
                static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
                Val::Int(START.get_or_init(std::time::Instant::now).elapsed().as_nanos() as i128)
            }
            "time.sys_wall" => Val::Int(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos() as i128)),
            "time.sys_sleep" | "task.sys_pause" => {
                std::thread::sleep(std::time::Duration::from_nanos(int(&a[0])?.max(0) as u64));
                Val::Unit
            }
            "Float.from_bits" => Val::Float(f64::from_bits(int(&a[0])? as i64 as u64)),
            "Float.bits" => match a[0] {
                Val::Float(x) => Val::Int(x.to_bits() as i64 as i128),
                _ => return trap("expected a float"),
            },
            "F32.bits" => match a[0] {
                Val::Float(x) => Val::Int((x as f32).to_bits() as i128),
                _ => return trap("expected a float"),
            },
            "Ptr.null" => Val::Int(0),
            "Ptr.alloc" => {
                let size = self.ptr_target(ret)?;
                let n = int(&a[0])?;
                if n < 0 {
                    return trap(format!("cannot allocate {n} values"));
                }
                Val::Int(self.mem.alloc(n as usize * size as usize) as i128)
            }
            "Ptr.free" => {
                let at = int(&a[0])? as u64;
                if at != 0 {
                    self.mem.free(at)?;
                }
                Val::Unit
            }
            "Ptr.offset" => {
                let size = self.ptr_target(tys[0])?;
                Val::Int(int(&a[0])? + int(&a[1])? * size as i128)
            }
            "Ptr.read" => {
                let size = self.scalar(ret)?;
                let bytes = self.mem.bytes(int(&a[0])? as u64, size as usize)?.to_vec();
                self.decode(&bytes, ret)
            }
            "Ptr.write" => {
                let size = self.scalar(tys[1])?;
                let bytes = self.encode(&a[1], tys[1]);
                self.mem.bytes(int(&a[0])? as u64, size as usize)?.copy_from_slice(&bytes);
                Val::Unit
            }
            "Str.to_c" => {
                let s = text(&a[0])?.to_string();
                let at = self.mem.alloc(s.len() + 1);
                self.mem.bytes(at, s.len())?.copy_from_slice(s.as_bytes());
                Val::Int(at as i128)
            }
            "Str.from_c" => {
                let at = int(&a[0])? as u64;
                let mut out = vec![];
                loop {
                    let b = self.mem.bytes(at + out.len() as u64, 1)?[0];
                    if b == 0 {
                        break;
                    }
                    out.push(b);
                }
                match String::from_utf8(out) {
                    Ok(s) => Val::Str(Rc::from(s)),
                    Err(_) => return trap("C string is not valid UTF-8"),
                }
            }
            "Ptr.from_addr" | "Ptr.addr" => a.swap_remove(0),
            "Ptr.is_null" => Val::Bool(int(&a[0])? == 0),
            "env.args" => Val::List(Rc::new(self.args.iter().map(|x| Val::Str(Rc::from(x.as_str()))).collect())),
            "env.sys_get" => {
                let v = std::env::var(text(&a[0])?).ok();
                Val::Agg(Rc::new(vec![Val::Bool(v.is_some()), Val::Str(Rc::from(v.unwrap_or_default()))]))
            }
            "math.sqrt" => match &a[0] {
                Val::Float(x) => Val::Float(x.sqrt()),
                v => return trap(format!("sqrt of {v:?}")),
            },
            "Char.code" => {
                let Val::Char(c) = a[0] else { return trap("expected a character") };
                Val::Int(c as i128)
            }
            // Bytes are lists of their values (0 to 255) here.
            "Bytes.len" => Val::Int(len(&a[0])?),
            "Bytes.byte_at" => index(&a[0], &a[1])?,
            "Bytes.slice" => {
                let xs = list(&a[0])?;
                let (lo, hi) = (int(&a[1])?, int(&a[2])?);
                if lo < 0 || lo > hi || hi > xs.len() as i128 {
                    return trap("index out of bounds");
                }
                Val::List(Rc::new(xs[lo as usize..hi as usize].to_vec()))
            }
            "Bytes.join_all" => {
                let mut out = vec![];
                for p in list(&a[0])?.iter() {
                    out.extend(list(p)?.iter().cloned());
                }
                Val::List(Rc::new(out))
            }
            "Bytes.of" => Val::List(Rc::new(list(&a[0])?.iter().map(|v| Ok(Val::Int(int(v)? & 255))).collect::<R<Vec<_>>>()?)),
            "Str.to_bytes" => Val::List(Rc::new(text(&a[0])?.bytes().map(|b| Val::Int(b as i128)).collect())),
            "Bytes.text_unchecked" => {
                let bytes = list(&a[0])?.iter().map(|v| Ok(int(v)? as u8)).collect::<R<Vec<u8>>>()?;
                match String::from_utf8(bytes) {
                    Ok(s) => Val::Str(Rc::from(s.as_str())),
                    Err(_) => return trap("the bytes are not UTF-8"),
                }
            }
            "Str.byte_len" => Val::Int(text(&a[0])?.len() as i128),
            "Str.byte_at" => {
                let (s, i) = (text(&a[0])?, int(&a[1])?);
                match usize::try_from(i).ok().and_then(|i| s.as_bytes().get(i)) {
                    Some(b) => Val::Int(*b as i128),
                    None => return Err(oob(i, s.len())),
                }
            }
            "Str.byte_slice" => {
                let (s, lo, hi) = (text(&a[0])?, int(&a[1])?, int(&a[2])?);
                match usize::try_from(lo).ok().zip(usize::try_from(hi).ok()).and_then(|(lo, hi)| s.get(lo..hi)) {
                    Some(part) => Val::Str(Rc::from(part)),
                    None => return trap(format!("byte range {lo}..{hi} is not within `{s}` at character boundaries")),
                }
            }
            "Str.join_all" => {
                let Val::List(xs) = &a[0] else { return trap("expected a list") };
                let mut out = String::new();
                for x in xs.iter() {
                    out.push_str(text(x)?);
                }
                Val::Str(Rc::from(out))
            }
            "Char.from_code_unchecked" => match u32::try_from(int(&a[0])?).ok().and_then(char::from_u32) {
                Some(c) => Val::Char(c),
                None => return trap("invalid character code"),
            },
            _ => return trap(format!("`{name}` is not available yet")),
        })
    }

    fn default_of(&self, t: TyId) -> R<Val> {
        Ok(match self.cx.get(t) {
            Ty::Int(_) => Val::Int(0),
            Ty::Float(_) => Val::Float(0.0),
            Ty::Bool => Val::Bool(false),
            Ty::Char => Val::Char('\0'),
            Ty::Str => Val::Str(Rc::from("")),
            Ty::Unit => Val::Unit,
            Ty::Tuple(ts) => Val::Agg(Rc::new(ts.iter().map(|t| self.default_of(*t)).collect::<R<_>>()?)),
            Ty::Builtin(Builtin::List, _) | Ty::Bytes => Val::List(Rc::new(vec![])),
            Ty::Adt(id, _) if *id == self.cx.opt => opt(None),
            Ty::Adt(id, args) => match &self.cx.adt(*id).kind {
                AdtKind::Struct(fs) => {
                    let map: std::collections::HashMap<String, TyId> = self.cx.adt(*id).generics.iter().cloned().zip(args.iter().copied()).collect();
                    let mut cx_fields = vec![];
                    for f in fs {
                        let ft = subst_ro(self.cx, f.ty, &map);
                        cx_fields.push(self.default_of(ft)?);
                    }
                    Val::Agg(Rc::new(cx_fields))
                }
                AdtKind::Enum(_) => return trap("enums have no default value"),
            },
            _ => return trap("this type has no default value"),
        })
    }

    /// Render a value as `Show` does for derived and built-in types.
    pub fn show(&self, v: &Val, t: TyId) -> String {
        let mut s = String::new();
        self.show_into(&mut s, v, t, false);
        s
    }

    pub(crate) fn show_into(&self, s: &mut String, v: &Val, t: TyId, nested: bool) {
        match (v, self.cx.get(t)) {
            (Val::Int(i), _) => {
                let _ = write!(s, "{i}");
            }
            (Val::Float(x), Ty::Float(FloatTy::F32)) => {
                let _ = write!(s, "{:?}", *x as f32);
            }
            (Val::Float(x), _) => {
                let _ = write!(s, "{x:?}");
            }
            (Val::Bool(b), _) => {
                let _ = write!(s, "{b}");
            }
            (Val::Char(c), _) => {
                if nested {
                    let _ = write!(s, "{c:?}");
                } else {
                    s.push(*c);
                }
            }
            (Val::Str(x), _) => {
                if nested {
                    let _ = write!(s, "{:?}", x.as_ref());
                } else {
                    s.push_str(x);
                }
            }
            (Val::Unit, _) => s.push_str("()"),
            (Val::List(xs), Ty::Builtin(_, args)) => {
                let et = args.first().copied().unwrap_or(t);
                s.push('[');
                for (i, x) in xs.iter().enumerate() {
                    if i > 0 {
                        s.push_str(", ");
                    }
                    self.show_into(s, x, et, true);
                }
                s.push(']');
            }
            (Val::Agg(xs), Ty::Tuple(ts)) => {
                s.push('(');
                for (i, (x, t)) in xs.iter().zip(ts.iter()).enumerate() {
                    if i > 0 {
                        s.push_str(", ");
                    }
                    self.show_into(s, x, *t, true);
                }
                s.push(')');
            }
            (Val::Agg(xs), Ty::Adt(id, args)) => {
                let def = self.cx.adt(*id);
                let map: std::collections::HashMap<String, TyId> = def.generics.iter().cloned().zip(args.iter().copied()).collect();
                let AdtKind::Struct(fs) = &def.kind else { return };
                let _ = write!(s, "{} {{ ", def.name);
                for (i, (x, f)) in xs.iter().zip(fs).enumerate() {
                    if i > 0 {
                        s.push_str(", ");
                    }
                    let _ = write!(s, "{}: ", f.name);
                    self.show_into(s, x, subst_ro(self.cx, f.ty, &map), true);
                }
                s.push_str(" }");
            }
            (Val::Variant(tag, xs), Ty::Adt(id, args)) => {
                let def = self.cx.adt(*id);
                let map: std::collections::HashMap<String, TyId> = def.generics.iter().cloned().zip(args.iter().copied()).collect();
                let AdtKind::Enum(vs) = &def.kind else { return };
                let var = &vs[*tag as usize];
                s.push_str(&var.name);
                if var.fields.is_empty() {
                    return;
                }
                if var.named {
                    s.push_str(" { ");
                    for (i, (x, f)) in xs.iter().zip(&var.fields).enumerate() {
                        if i > 0 {
                            s.push_str(", ");
                        }
                        let _ = write!(s, "{}: ", f.name);
                        self.show_into(s, x, subst_ro(self.cx, f.ty, &map), true);
                    }
                    s.push_str(" }");
                } else {
                    s.push('(');
                    for (i, (x, f)) in xs.iter().zip(&var.fields).enumerate() {
                        if i > 0 {
                            s.push_str(", ");
                        }
                        self.show_into(s, x, subst_ro(self.cx, f.ty, &map), true);
                    }
                    s.push(')');
                }
            }
            (Val::Range(a, b), _) => {
                let _ = write!(s, "{a}..{b}");
            }
            (Val::Closure(..), _) => s.push_str("<function>"),
            // Static type unknown (library results before the core library exists): use the runtime shape.
            (Val::List(xs), _) => {
                s.push('[');
                for (i, x) in xs.iter().enumerate() {
                    if i > 0 {
                        s.push_str(", ");
                    }
                    self.show_into(s, x, t, true);
                }
                s.push(']');
            }
            (Val::Agg(xs), _) => {
                s.push('(');
                for (i, x) in xs.iter().enumerate() {
                    if i > 0 {
                        s.push_str(", ");
                    }
                    self.show_into(s, x, t, true);
                }
                s.push(')');
            }
            (v, _) => {
                let _ = write!(s, "{v:?}");
            }
        }
    }
}

/// Substitution without interning (the interpreter only reads the type context).
pub fn subst_ro(cx: &TyCtx, t: TyId, map: &std::collections::HashMap<String, TyId>) -> TyId {
    match cx.get(t) {
        Ty::Param(n) => map.get(n).copied().unwrap_or(t),
        _ => t,
    }
}

fn int_bounds(it: IntTy) -> (i128, i128) {
    if it.signed() { (-(1i128 << (it.bits() - 1)), (1i128 << (it.bits() - 1)) - 1) } else { (0, (1i128 << it.bits()) - 1) }
}

/// The `size` low bytes of a scalar, little-endian.
fn encode(v: &Val, size: u32) -> Vec<u8> {
    let raw: u64 = match v {
        Val::Int(i) => *i as u64,
        Val::Float(x) if size == 4 => (*x as f32).to_bits() as u64,
        Val::Float(x) => x.to_bits(),
        Val::Bool(b) => *b as u64,
        Val::Char(c) => *c as u64,
        _ => 0,
    };
    raw.to_le_bytes()[..size as usize].to_vec()
}

fn text(v: &Val) -> R<&str> {
    match v {
        Val::Str(s) => Ok(s),
        other => trap(format!("expected a string, found {other:?}")),
    }
}

/// The status code of the `fs` system interface (see `std/fs.sq`) and the value.
fn sys_status<T>(r: std::io::Result<T>) -> (Val, Option<T>) {
    use std::io::ErrorKind;
    match r {
        Ok(x) => (Val::Int(0), Some(x)),
        Err(e) => {
            let code = match e.kind() {
                ErrorKind::NotFound => 1,
                ErrorKind::PermissionDenied => 2,
                ErrorKind::AlreadyExists => 3,
                _ => 1000 + e.raw_os_error().unwrap_or(0) as i128,
            };
            (Val::Int(code), None)
        }
    }
}

fn opt(v: Option<Val>) -> Val {
    match v {
        Some(x) => Val::Variant(0, Rc::new(vec![x])),
        None => Val::Variant(1, Rc::new(vec![])),
    }
}

/// `x` modulo 2^bits of `it`, as a value of `it`.
/// An operation of a SIMD vector type (`I64x2.add`, `U8x16.cmp_eq`, ...), lane by lane. Vectors are lists
/// of their lanes; the lanes of an `F32x4` are rounded to 32 bits, as in a register.
fn vector_op(lane: crate::types::Lane, op: &str, a: Vec<Val>) -> R<Val> {
    use crate::types::Lane;
    let n = lane.count() as usize;
    let it = match lane {
        Lane::U8 => Some(IntTy::U8),
        Lane::I32 => Some(IntTy::I32),
        Lane::I64 => Some(IntTy::I64),
        _ => None,
    };
    let round = |x: Val| match x {
        Val::Float(f) if lane == Lane::F32 => Val::Float(f as f32 as f64),
        x => x,
    };
    let lanes = |v: &Val| -> R<Rc<Vec<Val>>> {
        match v {
            Val::List(xs) => Ok(xs.clone()),
            other => trap(format!("expected a vector, found {other:?}")),
        }
    };
    // The lane of a mask: all ones (as the mask's lane type: 255 for bytes, -1 for signed lanes) or zero.
    let truth = |b: bool| Val::Int(if !b { 0 } else if lane == Lane::U8 { 255 } else { -1 });
    let each = |f: &dyn Fn(&Val, &Val) -> R<Val>| -> R<Val> {
        let (x, y) = (lanes(&a[0])?, lanes(&a[1])?);
        let out: R<Vec<Val>> = x.iter().zip(y.iter()).map(|(p, q)| f(p, q)).collect();
        Ok(Val::List(Rc::new(out?)))
    };
    Ok(match op {
        "splat" => Val::List(Rc::new(vec![round(a[0].clone()); n])),
        "load_text" => {
            let Val::Str(s) = &a[0] else { return trap("expected a text") };
            let at = int(&a[1])?;
            if at < 0 || at + 16 > s.len() as i128 {
                return Err(oob(if at < 0 { at } else { at + 15 }, s.len()));
            }
            Val::List(Rc::new(s.as_bytes()[at as usize..at as usize + 16].iter().map(|b| Val::Int(*b as i128)).collect()))
        }
        "load" => {
            let xs = lanes(&a[0])?;
            let at = int(&a[1])?;
            if at < 0 || at + n as i128 > xs.len() as i128 {
                return Err(oob(if at < 0 { at } else { at + n as i128 - 1 }, xs.len()));
            }
            Val::List(Rc::new(xs[at as usize..at as usize + n].iter().map(|x| round(x.clone())).collect()))
        }
        "add" | "sub" | "mul" | "div" | "and" | "or" | "xor" => {
            let bop = match op {
                "add" => BinOp::Add,
                "sub" => BinOp::Sub,
                "mul" => BinOp::Mul,
                "div" => BinOp::Div,
                "and" => BinOp::And,
                "or" => BinOp::Or,
                _ => BinOp::Xor,
            };
            each(&|p, q| Ok(round(bin(bop, p.clone(), q.clone(), it)?)))?
        }
        "wrap_add" | "wrap_sub" => each(&|p, q| {
            let (x, y) = (int(p)?, int(q)?);
            Ok(Val::Int(wrap_to(if op == "wrap_add" { x.wrapping_add(y) } else { x.wrapping_sub(y) }, it.unwrap_or(IntTy::I64))))
        })?,
        "cmp_eq" | "cmp_ne" | "cmp_lt" | "cmp_le" | "cmp_gt" | "cmp_ge" => {
            let bop = match op {
                "cmp_eq" => BinOp::Eq,
                "cmp_ne" => BinOp::Ne,
                "cmp_lt" => BinOp::Lt,
                "cmp_le" => BinOp::Le,
                "cmp_gt" => BinOp::Gt,
                _ => BinOp::Ge,
            };
            each(&|p, q| Ok(truth(matches!(bin(bop, p.clone(), q.clone(), it)?, Val::Bool(true)))))?
        }
        "min" | "max" => each(&|p, q| {
            let (Val::Float(x), Val::Float(y)) = (p, q) else { return trap("min of non-floats") };
            Ok(Val::Float(if (op == "min" && x < y) || (op == "max" && x > y) { *x } else { *y }))
        })?,
        "select" => {
            let (m, x, y) = (lanes(&a[0])?, lanes(&a[1])?, lanes(&a[2])?);
            Val::List(Rc::new((0..n).map(|i| if matches!(m[i], Val::Int(0)) { y[i].clone() } else { x[i].clone() }).collect()))
        }
        "mask" => {
            let xs = lanes(&a[0])?;
            let mut bits = 0i128;
            for (i, x) in xs.iter().enumerate() {
                let top = match x {
                    Val::Int(v) if lane == Lane::U8 => *v >= 128,
                    Val::Int(v) => *v < 0,
                    Val::Float(f) => f.is_sign_negative(),
                    _ => false,
                };
                bits |= i128::from(top) << i;
            }
            Val::Int(bits)
        }
        _ => return trap(format!("unknown vector operation `{op}`")),
    })
}

fn wrap_to(x: i128, it: IntTy) -> i128 {
    let bits = it.bits() as i128;
    let r = x & ((1i128 << bits) - 1);
    if it.signed() && r >> (bits - 1) & 1 == 1 { r - (1i128 << bits) } else { r }
}

fn int(v: &Val) -> R<i128> {
    match v {
        Val::Int(i) => Ok(*i),
        other => trap(format!("expected an integer, found {other:?}")),
    }
}

/// The bytes of a `Bytes` value (a list of values here).
fn bytes_of(v: &Val) -> R<Vec<u8>> {
    list(v)?.iter().map(|x| Ok(int(x)? as u8)).collect()
}

fn list(v: &Val) -> R<&Rc<Vec<Val>>> {
    match v {
        Val::List(xs) => Ok(xs),
        other => trap(format!("expected a list, found {other:?}")),
    }
}

fn len(v: &Val) -> R<i128> {
    Ok(match v {
        Val::List(xs) => xs.len() as i128,
        Val::Str(s) => s.chars().count() as i128,
        Val::Range(a, b) => (b - a).max(0),
        other => return trap(format!("length of {other:?}")),
    })
}

fn oob(i: i128, n: usize) -> Trap {
    Trap { msg: format!("index {i} out of bounds for length {n}"), trace: vec![] }
}

fn index(c: &Val, i: &Val) -> R<Val> {
    let i = int(i)?;
    match c {
        Val::List(xs) => {
            if i < 0 || i as usize >= xs.len() {
                return Err(oob(i, xs.len()));
            }
            Ok(xs[i as usize].clone())
        }
        Val::Str(s) => s.chars().nth(i.max(0) as usize).map(Val::Char).ok_or_else(|| oob(i, s.chars().count())),
        Val::Range(a, b) => {
            if i < 0 || a + i >= *b {
                return Err(oob(i, (b - a).max(0) as usize));
            }
            Ok(Val::Int(a + i))
        }
        other => trap(format!("cannot index {other:?}")),
    }
}

/// Keep an integer result inside its type's range, trapping on overflow.
fn fit(x: i128, t: Option<IntTy>) -> R<Val> {
    let t = t.unwrap_or(IntTy::I64);
    let bits = t.bits();
    let (lo, hi) = if t.signed() { (-(1i128 << (bits - 1)), (1i128 << (bits - 1)) - 1) } else { (0, (1i128 << bits) - 1) };
    if x < lo || x > hi {
        return trap(format!("integer overflow: {x} does not fit in {}", t.name()));
    }
    Ok(Val::Int(x))
}

fn bin(op: BinOp, a: Val, b: Val, it: Option<IntTy>) -> R<Val> {
    use BinOp::*;
    Ok(match (a, b) {
        (Val::Int(x), Val::Int(y)) => match op {
            Add => fit(x + y, it)?,
            Sub => fit(x - y, it)?,
            Mul => fit(x.checked_mul(y).ok_or_else(|| Trap { msg: "integer overflow".into(), trace: vec![] })?, it)?,
            Div | Rem => {
                if y == 0 {
                    return trap("division by zero");
                }
                let r = if op == Div { x / y } else { x % y };
                fit(r, it)?
            }
            And => Val::Int(x & y),
            Or => Val::Int(x | y),
            Xor => Val::Int(x ^ y),
            Shl | Shr => {
                let bits = it.unwrap_or(IntTy::I64).bits() as i128;
                if !(0..bits).contains(&y) {
                    return trap(format!("shift by {y} is out of range for a {bits}-bit integer"));
                }
                if op == Shl {
                    let mask = if bits == 128 { -1 } else { (1i128 << bits) - 1 };
                    let r = (x << y) & mask;
                    // Re-interpret as signed when needed.
                    let r = if it.unwrap_or(IntTy::I64).signed() && r >> (bits - 1) & 1 == 1 { r - (1i128 << bits) } else { r };
                    Val::Int(r)
                } else {
                    Val::Int(x >> y)
                }
            }
            Eq => Val::Bool(x == y),
            Ne => Val::Bool(x != y),
            Lt => Val::Bool(x < y),
            Le => Val::Bool(x <= y),
            Gt => Val::Bool(x > y),
            Ge => Val::Bool(x >= y),
        },
        (Val::Float(x), Val::Float(y)) => match op {
            Add => Val::Float(x + y),
            Sub => Val::Float(x - y),
            Mul => Val::Float(x * y),
            Div => Val::Float(x / y),
            Rem => Val::Float(x % y),
            Eq => Val::Bool(x == y),
            Ne => Val::Bool(x != y),
            Lt => Val::Bool(x < y),
            Le => Val::Bool(x <= y),
            Gt => Val::Bool(x > y),
            Ge => Val::Bool(x >= y),
            _ => return trap("bit operation on floats"),
        },
        (a, b) => match op {
            Eq => Val::Bool(cmp_vals(&a, &b) == std::cmp::Ordering::Equal),
            Ne => Val::Bool(cmp_vals(&a, &b) != std::cmp::Ordering::Equal),
            Lt => Val::Bool(cmp_vals(&a, &b) == std::cmp::Ordering::Less),
            Le => Val::Bool(cmp_vals(&a, &b) != std::cmp::Ordering::Greater),
            Gt => Val::Bool(cmp_vals(&a, &b) == std::cmp::Ordering::Greater),
            Ge => Val::Bool(cmp_vals(&a, &b) != std::cmp::Ordering::Less),
            _ => return trap(format!("cannot apply {op:?} to {a:?} and {b:?}")),
        },
    })
}

/// Structural ordering used by derived `Eq`/`Ord` and the built-in collections.
pub fn cmp_vals(a: &Val, b: &Val) -> std::cmp::Ordering {
    use std::cmp::Ordering::*;
    match (a, b) {
        (Val::Int(x), Val::Int(y)) => x.cmp(y),
        (Val::Float(x), Val::Float(y)) => x.partial_cmp(y).unwrap_or(Equal),
        (Val::Bool(x), Val::Bool(y)) => x.cmp(y),
        (Val::Char(x), Val::Char(y)) => x.cmp(y),
        (Val::Str(x), Val::Str(y)) => x.cmp(y),
        (Val::Unit, Val::Unit) => Equal,
        (Val::Agg(x), Val::Agg(y)) | (Val::List(x), Val::List(y)) => {
            for (p, q) in x.iter().zip(y.iter()) {
                let o = cmp_vals(p, q);
                if o != Equal {
                    return o;
                }
            }
            x.len().cmp(&y.len())
        }
        (Val::Variant(t, x), Val::Variant(u, y)) => t.cmp(u).then_with(|| {
            for (p, q) in x.iter().zip(y.iter()) {
                let o = cmp_vals(p, q);
                if o != Equal {
                    return o;
                }
            }
            Equal
        }),
        (Val::Range(a, b), Val::Range(c, d)) => (a, b).cmp(&(c, d)),
        _ => Equal,
    }
}

fn hash(v: &Val) -> u64 {
    // FNV-1a over a structural encoding.
    fn go(v: &Val, h: &mut u64) {
        let mut eat = |bytes: &[u8]| {
            for b in bytes {
                *h ^= *b as u64;
                *h = h.wrapping_mul(0x100000001b3);
            }
        };
        match v {
            Val::Int(i) => eat(&i.to_le_bytes()),
            Val::Float(x) => eat(&x.to_bits().to_le_bytes()),
            Val::Bool(b) => eat(&[*b as u8]),
            Val::Char(c) => eat(&(*c as u32).to_le_bytes()),
            Val::Str(s) => eat(s.as_bytes()),
            Val::Unit => eat(&[0]),
            Val::Agg(xs) | Val::List(xs) => xs.iter().for_each(|x| go(x, h)),
            Val::Variant(t, xs) => {
                eat(&t.to_le_bytes());
                xs.iter().for_each(|x| go(x, h));
            }
            Val::Range(a, b) => {
                eat(&a.to_le_bytes());
                eat(&b.to_le_bytes());
            }
            Val::Closure(f, _) => eat(&f.0.to_le_bytes()),
        }
    }
    let mut h = 0xcbf29ce484222325u64;
    go(v, &mut h);
    h
}

/// Run `fid` with shadow reference counting. Returns the result, the errors
/// found, and the number of objects still alive after the caller drops the result.
pub fn run_checked(prog: &Program, cx: &TyCtx, fid: FuncId, args: Vec<Val>) -> (R<Val>, Vec<String>, usize) {
    let mut it = Interp::new(prog, cx);
    it.rc = Some(Shadow::default());
    let r = it.call(fid, args);
    let mut sh = it.rc.take().unwrap();
    if let Ok(v) = &r
        && crate::rc::is_heap(cx, prog.func(fid).ret)
    {
        sh.release(v);
    }
    let live = sh.live();
    (r, sh.errors, live)
}

/// Result of running one test.
#[derive(Debug)]
pub struct TestOutcome {
    pub name: String,
    pub result: Result<(), Trap>,
    pub micros: u128,
    /// Generated cases run, for property tests.
    pub cases: Option<u32>,
}

/// Run every test of a program.
pub fn run_tests(prog: &Program, cx: &TyCtx) -> Vec<TestOutcome> {
    let mut out = vec![];
    for (name, fid) in &prog.tests {
        let mut it = Interp::new(prog, cx);
        let start = std::time::Instant::now();
        let r = it.call(*fid, vec![]).map(|_| ());
        out.push(TestOutcome { name: name.clone(), result: r, micros: start.elapsed().as_micros(), cases: None });
    }
    for (name, fid, params) in &prog.props {
        let start = std::time::Instant::now();
        let p = crate::prop::run(prog, cx, name, *fid, params);
        out.push(TestOutcome { name: name.clone(), result: p.result, micros: start.elapsed().as_micros(), cases: Some(p.cases) });
    }
    out
}
