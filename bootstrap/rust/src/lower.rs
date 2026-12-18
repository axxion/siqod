//! Lowering from the type-checked AST to SIR.
//!
//! - Variables become SSA values through Braun et al.'s on-the-fly construction
//!   ("Simple and Efficient Construction of SSA Form", 2013): no dominance
//!   frontiers, block parameters are created when a variable is read in a block
//!   whose predecessors are not yet all known.
//! - Generic functions and methods are instantiated on demand per type
//!   substitution (monomorphization).
//! - Closures are lifted to functions taking their captures first.
//! - `mut` parameters are copy-in/copy-out: callees return `(result, muts...)`
//!   and callers write the values back into the argument places.
//! - Contracts (`requires`, `ensures`, `invariant`) and `assert` become traps.

use std::collections::{HashMap, HashSet};

use crate::ast::{self, *};
use crate::resolve::{Def, Resolution};
use crate::sir::{self, BlockId, Const, Func, FuncId, Inst, Program, Term, Value};
use crate::tyctx::{FnSig, TyCtx};
use crate::typeck::{MethodOrigin, TryConv, TypeckResult};
use crate::types::*;

#[derive(Clone, Copy, Debug)]
pub struct Options {
    /// Emit run-time checks for `requires`, `ensures` and `invariant`.
    pub contracts: bool,
    /// Steps one `comptime` expression may take.
    pub comptime_fuel: u64,
    /// Optimizer passes to run after `comptime` evaluation (`crate::opt`); 0 turns the optimizer off.
    pub opt: u32,
}

impl Default for Options {
    fn default() -> Self {
        Options { contracts: true, comptime_fuel: 100_000_000, opt: crate::opt::ALL }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum FnRef {
    /// Top-level function, by module item index.
    Item(u32),
    /// Method of `TyCtx::impls[i]`.
    Impl(u32, String),
    /// Default method body of a trait.
    TraitDefault(String, String),
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct InstKey {
    f: FnRef,
    subst: Vec<(String, TyId)>,
}

/// Library methods that change their receiver. Until the core library has
/// signatures (1.10) these return `(result, new_receiver)`.
pub const MUTATING_BUILTINS: &[&str] = &["push", "pop", "insert", "remove", "clear", "sort", "reverse", "extend", "truncate", "set", "append"];

pub struct Lowerer<'a> {
    module: &'a Module,
    res: &'a Resolution,
    cx: &'a mut TyCtx,
    tr: &'a TypeckResult,
    opts: Options,
    prog: Program,
    instances: HashMap<InstKey, FuncId>,
    queue: Vec<(FuncId, InstKey)>,
    consts: HashMap<String, FuncId>,
    closures: u32,
    /// Structural equality functions by type (see `eq_function`).
    eq_fns: HashMap<TyId, FuncId>,
    /// Structural hash functions by type (see `hash_function`).
    hash_fns: HashMap<TyId, FuncId>,
    /// Structural ordering functions by type (see `cmp_function`).
    cmp_fns: HashMap<TyId, FuncId>,
}

pub fn lower(module: &Module, res: &Resolution, cx: &mut TyCtx, tr: &TypeckResult, opts: Options) -> Program {
    let mut l = Lowerer { module, res, cx, tr, opts, prog: Program::default(), instances: HashMap::new(), queue: vec![], consts: HashMap::new(), closures: 0, eq_fns: HashMap::new(), hash_fns: HashMap::new(), cmp_fns: HashMap::new() };
    for item in &module.items {
        if let ItemKind::Extern(e) = &item.kind {
            let lib = link_name(item).unwrap_or("c");
            for f in &e.items {
                if let ItemKind::Fn(d) = &f.kind {
                    l.prog.externs.insert(d.name.name.clone(), lib.to_string());
                }
            }
        }
    }
    // A program whose `main` waits runs it through the scheduler (`coro.rs`). Requested first, it
    // is lowered last.
    if let Some(i) = module.items.iter().position(|i| matches!(&i.kind, ItemKind::Fn(f) if f.name.name == "task.sys_run_main")) {
        l.request(FnRef::Item(i as u32), HashMap::new());
    }
    for (i, item) in module.items.iter().enumerate() {
        match &item.kind {
            // Library functions are lowered only when used.
            ItemKind::Fn(f) if f.body.is_some() && item.origin.is_none() && f.generics.iter().all(|g| g.name.name.starts_with(|c: char| c.is_ascii_lowercase())) => {
                let id = l.request(FnRef::Item(i as u32), HashMap::new());
                if f.name.name == "main" {
                    l.prog.main = Some(id);
                }
            }
            ItemKind::Const(c) => {
                l.const_fn(&c.name.name);
            }
            _ => {}
        }
    }
    for item in &module.items {
        if let ItemKind::Test(t) = &item.kind {
            // A property takes its generated inputs as parameters.
            let (mut tys, mut bind, mut names) = (vec![], vec![], vec![]);
            for (i, p) in t.params.iter().enumerate() {
                if let Some(Def::Local(lid)) = l.res.uses.get(&p.name.span.lo).copied() {
                    let ty = l.tr.local_types.get(lid as usize).copied().unwrap_or(l.cx.common.error);
                    tys.push(ty);
                    bind.push((Var::Local(lid), i));
                    names.push(p.name.name.clone());
                }
            }
            let unit = l.cx.common.unit;
            let label = format!("{} \"{}\"", if t.is_prop { "prop" } else { "test" }, t.name);
            let id = l.reserve(label.clone());
            let mut fl = FnLower::new(&mut l, Func::new(label, tys, unit, vec![]), HashMap::new(), unit);
            fl.body(&t.body, &bind, &[]);
            let f = fl.finish();
            l.prog.funcs[id.0 as usize] = f;
            if t.is_prop {
                l.prog.props.push((t.name.clone(), id, names));
            } else {
                l.prog.tests.push((t.name.clone(), id));
            }
        }
    }
    while let Some((id, key)) = l.queue.pop() {
        l.lower_instance(id, key);
    }
    for f in &mut l.prog.funcs {
        f.remove_unreachable();
    }
    l.prog
}

/// The library named by `@link("name")`.
fn link_name(item: &Item) -> Option<&str> {
    let a = item.attrs.iter().find(|a| a.name.name == "link")?;
    match &a.args.first()?.kind {
        ExprKind::Str(parts) => match parts.as_slice() {
            [ast::StrPart::Lit(s)] => Some(s),
            _ => None,
        },
        _ => None,
    }
}

/// Bind generic names in `pat` by structural comparison with `conc`.
fn match_ty(cx: &TyCtx, pat: TyId, conc: TyId, map: &mut HashMap<String, TyId>) {
    match (cx.get(pat), cx.get(conc)) {
        (Ty::Param(n), _) => {
            map.entry(n.clone()).or_insert(conc);
        }
        (Ty::Tuple(a), Ty::Tuple(b)) | (Ty::Adt(_, a), Ty::Adt(_, b)) | (Ty::Builtin(_, a), Ty::Builtin(_, b)) => {
            for (x, y) in a.clone().into_iter().zip(b.clone()) {
                match_ty(cx, x, y, map);
            }
        }
        (Ty::Fn { params: a, ret: r1, .. }, Ty::Fn { params: b, ret: r2, .. }) => {
            for (x, y) in a.clone().into_iter().zip(b.clone()) {
                match_ty(cx, x, y, map);
            }
            match_ty(cx, *r1, *r2, map);
        }
        _ => {}
    }
}

impl<'a> Lowerer<'a> {
    /// The function comparing two values of the tuple, struct or enum type `t` for equality,
    /// field by field (equal tags first, for an enum). Recursive types reach themselves through
    /// the reserved id.
    fn eq_function(&mut self, t: TyId) -> FuncId {
        if let Some(f) = self.eq_fns.get(&t) {
            return *f;
        }
        let bool_t = self.cx.common.bool;
        let int = self.cx.common.int;
        let name = format!("eq[{}]", self.cx.show(t));
        let fid = self.reserve(name.clone());
        self.eq_fns.insert(t, fid);
        let mut func = Func::new(name, vec![t, t], bool_t, vec![]);
        func.borrowed = vec![true, true];
        let mut fl = FnLower::new(self, func, HashMap::new(), bool_t);
        fl.fn_name = "eq".into();
        let params = fl.f.blocks[0].params.clone();
        let (a, b) = (params[0], params[1]);
        let fail = fl.new_block();
        match fl.l.cx.get(t).clone() {
            Ty::Tuple(ts) => {
                for (i, ft) in ts.into_iter().enumerate() {
                    let x = fl.emit(Inst::TupleGet(a, i as u32), ft);
                    let y = fl.emit(Inst::TupleGet(b, i as u32), ft);
                    let c = fl.eq(x, y, ft);
                    fl.branch_or_fail(c, fail);
                }
            }
            Ty::Adt(id, args) => {
                let def = fl.l.cx.adt(id).clone();
                let map: HashMap<String, TyId> = def.generics.iter().cloned().zip(args).collect();
                match &def.kind {
                    AdtKind::Struct(fs) => {
                        for (i, f) in fs.iter().enumerate() {
                            let ft = fl.l.cx.subst(f.ty, &map);
                            let x = fl.emit(Inst::Field(a, i as u32), ft);
                            let y = fl.emit(Inst::Field(b, i as u32), ft);
                            let c = fl.eq(x, y, ft);
                            fl.branch_or_fail(c, fail);
                        }
                    }
                    AdtKind::Enum(vs) => {
                        let ta = fl.emit(Inst::Tag(a), int);
                        let tb = fl.emit(Inst::Tag(b), int);
                        let same = fl.emit(Inst::Bin(sir::BinOp::Eq, ta, tb), bool_t);
                        fl.branch_or_fail(same, fail);
                        let done = fl.new_block();
                        for (vi, v) in vs.iter().enumerate() {
                            if v.fields.is_empty() {
                                continue;
                            }
                            let here = fl.new_block();
                            let next = fl.new_block();
                            let is_v = fl.cmp_const(ta, Const::Int(vi as i128), int);
                            fl.term(Term::Branch(is_v, here, vec![], next, vec![]));
                            fl.seal(here);
                            fl.switch_to(here);
                            for (k, f) in v.fields.iter().enumerate() {
                                let ft = fl.l.cx.subst(f.ty, &map);
                                let x = fl.emit(Inst::VariantField(a, vi as u32, k as u32), ft);
                                let y = fl.emit(Inst::VariantField(b, vi as u32, k as u32), ft);
                                let c = fl.eq(x, y, ft);
                                fl.branch_or_fail(c, fail);
                            }
                            fl.jump(done, vec![]);
                            fl.seal(next);
                            fl.switch_to(next);
                        }
                        fl.jump(done, vec![]);
                        fl.seal(done);
                        fl.switch_to(done);
                    }
                }
            }
            _ => {}
        }
        let yes = fl.emit(Inst::Const(Const::Bool(true)), bool_t);
        fl.ret(yes);
        fl.seal(fail);
        fl.switch_to(fail);
        let no = fl.emit(Inst::Const(Const::Bool(false)), bool_t);
        fl.ret(no);
        let f = fl.finish();
        self.prog.funcs[fid.0 as usize] = f;
        fid
    }

    /// The function ordering two values of the tuple, struct or enum type `t`: 0, 1 or 2 (`Less`,
    /// `Equal`, `Greater`, the tag of `Order`), field by field (the variant index first, for an enum).
    /// Recursive types reach themselves through the reserved id.
    fn cmp_function(&mut self, t: TyId) -> FuncId {
        if let Some(f) = self.cmp_fns.get(&t) {
            return *f;
        }
        let int = self.cx.common.int;
        let name = format!("cmp[{}]", self.cx.show(t));
        let fid = self.reserve(name.clone());
        self.cmp_fns.insert(t, fid);
        let mut func = Func::new(name, vec![t, t], int, vec![]);
        func.borrowed = vec![true, true];
        let mut fl = FnLower::new(self, func, HashMap::new(), int);
        fl.fn_name = "cmp".into();
        let params = fl.f.blocks[0].params.clone();
        let (a, b) = (params[0], params[1]);
        match fl.l.cx.get(t).clone() {
            Ty::Tuple(ts) => {
                for (i, ft) in ts.into_iter().enumerate() {
                    let x = fl.emit(Inst::TupleGet(a, i as u32), ft);
                    let y = fl.emit(Inst::TupleGet(b, i as u32), ft);
                    fl.cmp_or_ret(x, y, ft);
                }
            }
            Ty::Adt(id, args) => {
                let def = fl.l.cx.adt(id).clone();
                let map: HashMap<String, TyId> = def.generics.iter().cloned().zip(args).collect();
                match &def.kind {
                    AdtKind::Struct(fs) => {
                        for (i, f) in fs.iter().enumerate() {
                            let ft = fl.l.cx.subst(f.ty, &map);
                            let x = fl.emit(Inst::Field(a, i as u32), ft);
                            let y = fl.emit(Inst::Field(b, i as u32), ft);
                            fl.cmp_or_ret(x, y, ft);
                        }
                    }
                    AdtKind::Enum(vs) => {
                        let ta = fl.emit(Inst::Tag(a), int);
                        let tb = fl.emit(Inst::Tag(b), int);
                        fl.cmp_or_ret(ta, tb, int);
                        let done = fl.new_block();
                        for (vi, v) in vs.iter().enumerate() {
                            if v.fields.is_empty() {
                                continue;
                            }
                            let here = fl.new_block();
                            let next = fl.new_block();
                            let is_v = fl.cmp_const(ta, Const::Int(vi as i128), int);
                            fl.term(Term::Branch(is_v, here, vec![], next, vec![]));
                            fl.seal(here);
                            fl.switch_to(here);
                            for (k, f) in v.fields.iter().enumerate() {
                                let ft = fl.l.cx.subst(f.ty, &map);
                                let x = fl.emit(Inst::VariantField(a, vi as u32, k as u32), ft);
                                let y = fl.emit(Inst::VariantField(b, vi as u32, k as u32), ft);
                                fl.cmp_or_ret(x, y, ft);
                            }
                            fl.jump(done, vec![]);
                            fl.seal(next);
                            fl.switch_to(next);
                        }
                        fl.jump(done, vec![]);
                        fl.seal(done);
                        fl.switch_to(done);
                    }
                }
            }
            _ => {}
        }
        let equal = fl.emit(Inst::Const(Const::Int(1)), int);
        fl.ret(equal);
        let f = fl.finish();
        self.prog.funcs[fid.0 as usize] = f;
        fid
    }

    /// The function hashing a value of the tuple, struct or enum type `t` (an `Int`): the fields are
    /// mixed in order, after the variant index for an enum. Recursive types reach themselves
    /// through the reserved id.
    fn hash_function(&mut self, t: TyId) -> FuncId {
        if let Some(f) = self.hash_fns.get(&t) {
            return *f;
        }
        let int = self.cx.common.int;
        let name = format!("hash[{}]", self.cx.show(t));
        let fid = self.reserve(name.clone());
        self.hash_fns.insert(t, fid);
        let mut func = Func::new(name, vec![t], int, vec![]);
        func.borrowed = vec![true];
        let mut fl = FnLower::new(self, func, HashMap::new(), int);
        fl.fn_name = "hash".into();
        let a = fl.f.blocks[0].params[0];
        let zero = fl.emit(Inst::Const(Const::Int(0)), int);
        let mut h = zero;
        match fl.l.cx.get(t).clone() {
            Ty::Tuple(ts) => {
                for (i, ft) in ts.into_iter().enumerate() {
                    let x = fl.emit(Inst::TupleGet(a, i as u32), ft);
                    let hx = fl.hash_value(x, ft);
                    h = fl.call_inherent(int, "hash_mix", vec![h, hx], int);
                }
                fl.ret(h);
            }
            Ty::Adt(id, args) => {
                let def = fl.l.cx.adt(id).clone();
                let map: HashMap<String, TyId> = def.generics.iter().cloned().zip(args).collect();
                match &def.kind {
                    AdtKind::Struct(fs) => {
                        for (i, f) in fs.iter().enumerate() {
                            let ft = fl.l.cx.subst(f.ty, &map);
                            let x = fl.emit(Inst::Field(a, i as u32), ft);
                            let hx = fl.hash_value(x, ft);
                            h = fl.call_inherent(int, "hash_mix", vec![h, hx], int);
                        }
                        fl.ret(h);
                    }
                    AdtKind::Enum(vs) => {
                        let ta = fl.emit(Inst::Tag(a), int);
                        let base = fl.call_inherent(int, "hash_mix", vec![zero, ta], int);
                        for (vi, v) in vs.iter().enumerate() {
                            if v.fields.is_empty() {
                                continue;
                            }
                            let here = fl.new_block();
                            let next = fl.new_block();
                            let is_v = fl.cmp_const(ta, Const::Int(vi as i128), int);
                            fl.term(Term::Branch(is_v, here, vec![], next, vec![]));
                            fl.seal(here);
                            fl.switch_to(here);
                            let mut hv = base;
                            for (k, f) in v.fields.iter().enumerate() {
                                let ft = fl.l.cx.subst(f.ty, &map);
                                let x = fl.emit(Inst::VariantField(a, vi as u32, k as u32), ft);
                                let hx = fl.hash_value(x, ft);
                                hv = fl.call_inherent(int, "hash_mix", vec![hv, hx], int);
                            }
                            fl.ret(hv);
                            fl.seal(next);
                            fl.switch_to(next);
                        }
                        fl.ret(base);
                    }
                }
            }
            _ => fl.ret(h),
        }
        let f = fl.finish();
        self.prog.funcs[fid.0 as usize] = f;
        fid
    }

    fn reserve(&mut self, name: String) -> FuncId {
        let unit = self.cx.common.unit;
        self.prog.funcs.push(Func::new(name, vec![], unit, vec![]));
        FuncId(self.prog.funcs.len() as u32 - 1)
    }

    fn request(&mut self, f: FnRef, subst: HashMap<String, TyId>) -> FuncId {
        let mut s: Vec<(String, TyId)> = subst.into_iter().collect();
        s.sort();
        let key = InstKey { f, subst: s };
        if let Some(&id) = self.instances.get(&key) {
            return id;
        }
        let id = self.reserve(String::new());
        self.instances.insert(key.clone(), id);
        self.queue.push((id, key));
        id
    }

    fn const_fn(&mut self, name: &str) -> Option<FuncId> {
        if let Some(&id) = self.consts.get(name) {
            return Some(id);
        }
        let c = self.module.items.iter().find_map(|i| match &i.kind {
            ItemKind::Const(c) if c.name.name == name => Some(c),
            _ => None,
        })?;
        let ty = self.cx.consts.get(name).copied().flatten().unwrap_or(self.cx.common.error);
        let id = self.reserve(format!("const {name}"));
        self.consts.insert(name.to_string(), id);
        let mut fl = FnLower::new(self, Func::new(format!("const {name}"), vec![], ty, vec![]), HashMap::new(), ty);
        let v = fl.expr(&c.value);
        fl.ret(v);
        let f = fl.finish();
        self.prog.funcs[id.0 as usize] = f;
        Some(id)
    }

    fn decl(&self, f: &FnRef) -> Option<(&'a FnDecl, FnSig, Option<TyId>)> {
        let module = self.module;
        match f {
            FnRef::Item(i) => match &module.items[*i as usize].kind {
                ItemKind::Fn(d) => Some((d, self.cx.fns.get(&d.name.name)?.clone(), None)),
                _ => None,
            },
            FnRef::Impl(i, name) => {
                let im = &self.cx.impls[*i as usize];
                let ItemKind::Impl(ai) = &module.items[im.item as usize].kind else { return None };
                let d = ai.items.iter().find_map(|it| match &it.kind {
                    ItemKind::Fn(d) if &d.name.name == name => Some(d),
                    _ => None,
                })?;
                let sig = im.methods.iter().find(|m| &m.name == name)?.clone();
                Some((d, sig, Some(im.target)))
            }
            FnRef::TraitDefault(tr, name) => {
                let def = self.cx.traits.get(tr)?;
                let item = def.item?;
                let ItemKind::Trait(t) = &module.items[item as usize].kind else { return None };
                let d = t.items.iter().find_map(|it| match &it.kind {
                    ItemKind::Fn(d) if &d.name.name == name => Some(d),
                    _ => None,
                })?;
                Some((d, def.method(name)?.sig.clone(), None))
            }
        }
    }

    /// Is the function marked `@inline`?
    fn is_inline(&self, f: &FnRef) -> bool {
        let module = self.module;
        match f {
            FnRef::Item(i) => module.items[*i as usize].has_attr("inline"),
            FnRef::Impl(i, name) => {
                let im = &self.cx.impls[*i as usize];
                let ItemKind::Impl(ai) = &module.items[im.item as usize].kind else { return false };
                ai.items.iter().any(|it| matches!(&it.kind, ItemKind::Fn(d) if &d.name.name == name) && it.has_attr("inline"))
            }
            FnRef::TraitDefault(tr, name) => {
                let Some(item) = self.cx.traits.get(tr).and_then(|d| d.item) else { return false };
                let ItemKind::Trait(t) = &module.items[item as usize].kind else { return false };
                t.items.iter().any(|it| matches!(&it.kind, ItemKind::Fn(d) if &d.name.name == name) && it.has_attr("inline"))
            }
        }
    }

    fn lower_instance(&mut self, id: FuncId, key: InstKey) {
        let subst: HashMap<String, TyId> = key.subst.iter().cloned().collect();
        let Some((decl, sig, target)) = self.decl(&key.f) else { return };
        let self_ty = target.map(|t| self.cx.subst(t, &subst)).or_else(|| subst.get("Self").copied());
        let mut params = vec![];
        let mut muts = vec![];
        if sig.self_mode.is_some() {
            params.push(self_ty.unwrap_or(self.cx.common.error));
            if sig.self_mode == Some(ParamMode::Mut) {
                muts.push(0);
            }
        }
        for p in &sig.params {
            if p.mode == ParamMode::Mut {
                muts.push(params.len());
            }
            params.push(self.cx.subst(p.ty, &subst));
        }
        let ret = self.cx.subst(sig.ret, &subst);
        let mut name = match &key.f {
            FnRef::Item(_) => decl.name.name.clone(),
            FnRef::Impl(..) => format!("{}.{}", type_name(&self.cx.show(self_ty.unwrap_or(ret))), decl.name.name),
            FnRef::TraitDefault(tr, m) => format!("{tr}.{m}"),
        };
        let shown: Vec<String> = key.subst.iter().filter(|(k, _)| k != "Self" || matches!(key.f, FnRef::TraitDefault(..))).map(|(_, t)| self.cx.show(*t)).collect();
        if !shown.is_empty() {
            name = format!("{name}[{}]", shown.join(", "));
        }
        let mut func = Func::new(name, params, ret, muts);
        // `x: T` parameters are borrowed; `own` and `mut` parameters are owned.
        let mut modes = vec![];
        if let Some(m) = sig.self_mode {
            modes.push(m);
        }
        modes.extend(sig.params.iter().map(|p| p.mode));
        func.borrowed = modes.iter().map(|m| *m == ParamMode::Borrow).collect();
        func.inline = self.is_inline(&key.f);
        let mut fl = FnLower::new(self, func, subst, ret);
        fl.self_ty = self_ty;
        let Some(body) = &decl.body else { return };
        let mut bind: Vec<(Var, usize)> = vec![];
        let mut idx = 0;
        if sig.self_mode.is_some() {
            bind.push((Var::SelfV, 0));
            idx = 1;
        }
        for p in decl.params.iter().filter(|p| p.ty.is_some()) {
            if let Some(Def::Local(l)) = fl.l.res.uses.get(&p.name.span.lo) {
                bind.push((Var::Local(*l), idx));
            }
            idx += 1;
        }
        let mut_vars: Vec<Var> = fl.f.mut_params.iter().filter_map(|&i| bind.iter().find(|(_, j)| *j == i).map(|(v, _)| *v)).collect();
        fl.mut_vars = mut_vars;
        fl.fn_name = decl.name.name.clone();
        let requires: Vec<&Expr> = decl.requires.iter().collect();
        fl.ensures = decl.ensures.iter().collect();
        fl.body(body, &bind, &requires);
        let f = fl.finish();
        self.prog.funcs[id.0 as usize] = f;
    }

    /// Is method `name` of `impl` number `i` implemented by the compiler?
    fn impl_intrinsic(&self, i: usize, name: &str) -> bool {
        let ItemKind::Impl(im) = &self.module.items[self.cx.impls[i].item as usize].kind else { return false };
        im.items.iter().any(|it| matches!(&it.kind, ItemKind::Fn(f) if f.name.name == name) && it.has_attr("intrinsic"))
    }

    /// Impl providing `method` (declared by `tr` or one of its supertraits) for `self_ty`.
    fn find_impl(&mut self, self_ty: TyId, tr: &str, method: &str) -> Option<(usize, HashMap<String, TyId>)> {
        let head = self.cx.head(self_ty)?;
        for (i, im) in self.cx.impls.iter().enumerate() {
            let Some(t) = &im.trait_ else { continue };
            if self.cx.head(im.target) != Some(head) || !self.cx.trait_implies(t, tr) && !self.cx.trait_implies(tr, t) {
                continue;
            }
            if im.methods.iter().any(|m| m.name == method) {
                let mut map = HashMap::new();
                match_ty(self.cx, im.target, self_ty, &mut map);
                return Some((i, map));
            }
        }
        None
    }

    /// Inherent impl (`impl Int { ... }`) providing `method` for `self_ty`.
    fn find_inherent(&mut self, self_ty: TyId, method: &str) -> Option<(usize, HashMap<String, TyId>)> {
        let head = self.cx.head(self_ty)?;
        for (i, im) in self.cx.impls.iter().enumerate() {
            if im.trait_.is_some() || self.cx.head(im.target) != Some(head) {
                continue;
            }
            if im.methods.iter().any(|m| m.name == method) {
                let mut map = HashMap::new();
                match_ty(self.cx, im.target, self_ty, &mut map);
                return Some((i, map));
            }
        }
        None
    }

    /// Trait (and its supertraits) declaring `method` with a default body, if `self_ty` implements it by impl.
    fn default_body(&self, self_ty: TyId, tr: &str, method: &str) -> Option<String> {
        let def = self.cx.traits.get(tr)?;
        if def.method(method).is_some_and(|m| m.has_default) && def.item.is_some() {
            let head = self.cx.head(self_ty);
            if self.cx.impls.iter().any(|im| im.trait_.as_deref() == Some(tr) && self.cx.head(im.target) == head) {
                return Some(tr.to_string());
            }
        }
        def.supertraits.clone().iter().find_map(|s| self.default_body(self_ty, s, method))
    }
}

fn type_name(shown: &str) -> &str {
    shown.split('[').next().unwrap_or(shown)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Var {
    Local(u32),
    SelfV,
    Temp(u32),
}

struct LoopCtx {
    brk: BlockId,
    cont: BlockId,
    /// `loop` passes its `break` value as a parameter of `brk`.
    has_value: bool,
    defer_depth: usize,
}

struct FnLower<'l, 'a> {
    l: &'l mut Lowerer<'a>,
    f: Func,
    cur: BlockId,
    subst: HashMap<String, TyId>,
    ret_ty: TyId,
    self_ty: Option<TyId>,
    fn_name: String,
    defs: HashMap<(Var, BlockId), Value>,
    var_ty: HashMap<Var, TyId>,
    sealed: HashSet<BlockId>,
    incomplete: HashMap<BlockId, Vec<(Var, Value)>>,
    preds: Vec<Vec<BlockId>>,
    loops: Vec<LoopCtx>,
    defers: Vec<Vec<&'a Expr>>,
    mut_vars: Vec<Var>,
    ensures: Vec<&'a Ensures>,
    temps: u32,
    /// The index of the field or variant each comptime for binding stands for, by local.
    reflect_index: HashMap<u32, u32>,
}

impl<'l, 'a> FnLower<'l, 'a> {
    fn new(l: &'l mut Lowerer<'a>, f: Func, subst: HashMap<String, TyId>, ret_ty: TyId) -> Self {
        let mut s = FnLower {
            l,
            f,
            cur: BlockId(0),
            subst,
            ret_ty,
            self_ty: None,
            fn_name: String::new(),
            defs: HashMap::new(),
            var_ty: HashMap::new(),
            sealed: HashSet::new(),
            incomplete: HashMap::new(),
            preds: vec![vec![]],
            loops: vec![],
            defers: vec![],
            mut_vars: vec![],
            ensures: vec![],
            temps: 0,
            reflect_index: HashMap::new(),
        };
        s.sealed.insert(BlockId(0));
        s
    }

    fn finish(mut self) -> Func {
        self.f.pos = 0;
        self.f
    }

    // ------------------------------------------------------------ blocks and SSA

    fn new_block(&mut self) -> BlockId {
        self.preds.push(vec![]);
        self.f.new_block()
    }

    fn emit(&mut self, inst: Inst, ty: TyId) -> Value {
        self.f.push(self.cur, inst, ty)
    }

    fn unit(&mut self) -> Value {
        let u = self.l.cx.common.unit;
        self.emit(Inst::Const(Const::Unit), u)
    }

    /// End the current block. Code after a terminator lands in a fresh block
    /// without predecessors, which is removed at the end.
    fn term(&mut self, t: Term) {
        for s in t.successors() {
            self.preds[s.0 as usize].push(self.cur);
        }
        self.f.blocks[self.cur.0 as usize].term = Some(t);
        let dead = self.new_block();
        self.sealed.insert(dead);
        self.cur = dead;
    }

    fn jump(&mut self, b: BlockId, args: Vec<Value>) {
        self.term(Term::Jump(b, args));
    }

    fn switch_to(&mut self, b: BlockId) {
        self.cur = b;
    }

    fn seal(&mut self, b: BlockId) {
        if let Some(list) = self.incomplete.remove(&b) {
            for (v, p) in list {
                self.add_operands(v, b, p);
            }
        }
        self.sealed.insert(b);
    }

    fn write(&mut self, v: Var, val: Value) {
        let ty = self.f.ty(val);
        self.var_ty.entry(v).or_insert(ty);
        self.defs.insert((v, self.cur), val);
    }

    fn read(&mut self, v: Var) -> Value {
        let b = self.cur;
        self.read_in(v, b)
    }

    fn read_in(&mut self, v: Var, b: BlockId) -> Value {
        if let Some(&x) = self.defs.get(&(v, b)) {
            return x;
        }
        let ty = self.var_ty.get(&v).copied().unwrap_or(self.l.cx.common.error);
        let val = if !self.sealed.contains(&b) {
            let p = self.f.add_param(b, ty);
            self.incomplete.entry(b).or_default().push((v, p));
            p
        } else if self.preds[b.0 as usize].len() == 1 {
            let p = self.preds[b.0 as usize][0];
            self.read_in(v, p)
        } else if self.preds[b.0 as usize].is_empty() {
            // Unreachable code: any value will do.
            let val = Value(self.f.values.len() as u32);
            self.f.values.push(sir::ValueData { ty, def: sir::ValueDef::Inst(Inst::Const(Const::Unit)), at: 0 });
            self.f.blocks[b.0 as usize].insts.insert(0, val);
            val
        } else {
            let p = self.f.add_param(b, ty);
            self.defs.insert((v, b), p);
            self.add_operands(v, b, p);
            p
        };
        self.defs.insert((v, b), val);
        val
    }

    fn add_operands(&mut self, v: Var, b: BlockId, _param: Value) {
        for pred in self.preds[b.0 as usize].clone() {
            let val = self.read_in(v, pred);
            match self.f.blocks[pred.0 as usize].term.as_mut() {
                Some(Term::Jump(t, args)) if *t == b => args.push(val),
                Some(Term::Branch(_, x, a, y, c)) => {
                    if *x == b {
                        a.push(val);
                    } else if *y == b {
                        c.push(val);
                    }
                }
                _ => {}
            }
        }
    }

    // ------------------------------------------------------------ types

    fn ty(&mut self, t: TyId) -> TyId {
        let t = self.l.cx.subst(t, &self.subst);
        // Inference variables left open come from library calls without signatures
        // (until the core library exists); their results are unit-like.
        if matches!(self.l.cx.get(t), Ty::Var(_)) { self.l.cx.common.unit } else { t }
    }

    fn ty_of(&mut self, e: &Expr) -> TyId {
        match self.l.tr.expr_types.get(&(e.span.lo, e.span.hi)) {
            Some(&t) => self.ty(t),
            None => self.l.cx.common.unit,
        }
    }

    fn is_unit(&self, t: TyId) -> bool {
        matches!(self.l.cx.get(t), Ty::Unit | Ty::Never)
    }

    fn local(&self, span: crate::source::Span) -> Option<u32> {
        match self.l.res.uses.get(&span.lo) {
            Some(Def::Local(l)) => Some(*l),
            _ => None,
        }
    }

    fn local_ty(&mut self, l: u32) -> TyId {
        let t = self.l.tr.local_types.get(l as usize).copied().unwrap_or(self.l.cx.common.error);
        self.ty(t)
    }

    // ------------------------------------------------------------ function bodies

    fn body(&mut self, b: &'a Block, bind: &[(Var, usize)], requires: &[&'a Expr]) {
        let entry_params = self.f.blocks[0].params.clone();
        for (v, i) in bind {
            self.write(*v, entry_params[*i]);
        }
        if self.l.opts.contracts {
            for (i, r) in requires.iter().enumerate() {
                let c = self.expr(r);
                let msg = format!("requires #{} of `{}` failed", i + 1, self.fn_name);
                self.check(c, msg);
            }
        }
        let v = self.block(b);
        self.ret(v);
    }

    /// Trap with `msg` unless `cond` holds.
    fn check(&mut self, cond: Value, msg: String) {
        let ok = self.new_block();
        let fail = self.new_block();
        self.term(Term::Branch(cond, ok, vec![], fail, vec![]));
        self.seal(ok);
        self.seal(fail);
        self.switch_to(fail);
        // At the condition: a contract is checked outside the expressions it is written in.
        let at = if self.f.values[cond.0 as usize].at != 0 { self.f.values[cond.0 as usize].at } else { self.f.pos };
        self.term(Term::Trap(msg, at));
        self.switch_to(ok);
    }

    fn run_defers(&mut self, down_to: usize) {
        let scopes: Vec<Vec<&'a Expr>> = self.defers[down_to..].to_vec();
        for scope in scopes.iter().rev() {
            for e in scope.iter().rev() {
                self.expr(e);
            }
        }
    }

    fn ret(&mut self, v: Value) {
        self.run_defers(0);
        if self.l.opts.contracts && !self.ensures.is_empty() {
            for (i, en) in self.ensures.clone().into_iter().enumerate() {
                if let Some(b) = &en.binding
                    && let Some(l) = self.local(b.span)
                {
                    self.write(Var::Local(l), v);
                }
                let c = self.expr(&en.cond);
                let msg = format!("ensures #{} of `{}` failed", i + 1, self.fn_name);
                self.check(c, msg);
            }
        }
        let out = if self.mut_vars.is_empty() {
            v
        } else {
            let mut vals = vec![v];
            let mut tys = vec![self.ret_ty];
            for mv in self.mut_vars.clone() {
                let x = self.read(mv);
                tys.push(self.f.ty(x));
                vals.push(x);
            }
            let tt = self.l.cx.intern(Ty::Tuple(tys));
            self.emit(Inst::Tuple(vals), tt)
        };
        self.term(Term::Return(out));
    }

    // ------------------------------------------------------------ statements

    fn block(&mut self, b: &'a Block) -> Value {
        self.defers.push(vec![]);
        let mut last = None;
        let n = b.stmts.len();
        for (i, s) in b.stmts.iter().enumerate() {
            let v = self.stmt(s);
            if i + 1 == n && matches!(s.kind, StmtKind::Expr(_)) {
                last = v;
            }
        }
        let v = match last {
            Some(v) => v,
            None => self.unit(),
        };
        let depth = self.defers.len() - 1;
        self.run_defers(depth);
        self.defers.pop();
        v
    }

    fn stmt(&mut self, s: &'a Stmt) -> Option<Value> {
        let saved = self.f.pos;
        self.f.pos = s.span.lo + 1;
        let v = self.stmt_kind(s);
        self.f.pos = saved;
        v
    }

    fn stmt_kind(&mut self, s: &'a Stmt) -> Option<Value> {
        match &s.kind {
            StmtKind::Let { pat, init, .. } => {
                let v = self.expr(init);
                let t = self.f.ty(v);
                self.bind_irrefutable(pat, v, t);
                None
            }
            StmtKind::Var { name, init, .. } => {
                let v = self.expr(init);
                if let Some(l) = self.local(name.span) {
                    self.write(Var::Local(l), v);
                }
                None
            }
            StmtKind::Assign { op, place, value } => {
                let rhs = self.expr(value);
                if *op != AssignOp::Set
                    && let ExprKind::Index { base, args } = &place.kind
                    && let Some(vt) = self.map_value_ty(base)
                {
                    // `m[k] op= d`: one lookup, a missing key starts from the default value.
                    let bop = match op {
                        AssignOp::Add => ast::BinOp::Add,
                        AssignOp::Sub => ast::BinOp::Sub,
                        AssignOp::Mul => ast::BinOp::Mul,
                        AssignOp::Div => ast::BinOp::Div,
                        _ => ast::BinOp::Rem,
                    };
                    let int = self.l.cx.common.int;
                    let unit = self.l.cx.common.unit;
                    let bv = self.expr(base);
                    let bt = self.f.ty(bv);
                    let kv = self.expr(&args[0]);
                    let start = self.default_value(vt);
                    let slot = self.call_inherent_mut(base, bt, "slot", vec![bv, kv, start], int);
                    let bv = self.expr(base);
                    let cur = self.call_inherent(bt, "slot_get", vec![bv, slot], vt);
                    let new = self.arith(bop, cur, rhs, vt);
                    let bv = self.expr(base);
                    self.call_inherent_mut(base, bt, "slot_set", vec![bv, slot, new], unit);
                    return None;
                }
                let new = match op {
                    AssignOp::Set => rhs,
                    _ => {
                        let cur = self.expr(place);
                        let bop = match op {
                            AssignOp::Add => ast::BinOp::Add,
                            AssignOp::Sub => ast::BinOp::Sub,
                            AssignOp::Mul => ast::BinOp::Mul,
                            AssignOp::Div => ast::BinOp::Div,
                            _ => ast::BinOp::Rem,
                        };
                        let t = self.f.ty(cur);
                        self.arith(bop, cur, rhs, t)
                    }
                };
                self.assign(place, new);
                None
            }
            StmtKind::Defer(e) => {
                self.defers.last_mut().unwrap().push(e);
                None
            }
            StmtKind::Assert { cond, msg } => {
                let c = self.expr(cond);
                let text = match msg {
                    Some(Expr { kind: ExprKind::Str(parts), .. }) if parts.iter().all(|p| matches!(p, StrPart::Lit(_))) => parts
                        .iter()
                        .map(|p| match p {
                            StrPart::Lit(s) => s.as_str(),
                            _ => "",
                        })
                        .collect::<String>(),
                    _ => "assertion failed".into(),
                };
                if let Some(m) = msg
                    && !matches!(m.kind, ExprKind::Str(_))
                {
                    self.expr(m);
                }
                self.check(c, text);
                None
            }
            StmtKind::Expr(e) => Some(self.expr(e)),
        }
    }

    /// Store `v` into a place expression (`x`, `self`, `a.b`, `t.0`, `xs[i]`).
    fn assign(&mut self, place: &'a Expr, v: Value) {
        match &place.kind {
            ExprKind::Tuple(es) => {
                // `(a, b) = value`: the value is complete before the first target changes.
                let vt = self.f.ty(v);
                let Ty::Tuple(ts) = self.l.cx.get(vt).clone() else { return };
                for (i, (e, t)) in es.iter().zip(ts).enumerate() {
                    let part = self.emit(Inst::TupleGet(v, i as u32), t);
                    self.assign(e, part);
                }
            }
            ExprKind::Ident(_) => {
                if let Some(l) = self.local(place.span) {
                    self.write(Var::Local(l), v);
                }
            }
            ExprKind::SelfValue => self.write(Var::SelfV, v),
            ExprKind::Field { base, name } => {
                let bv = self.expr(base);
                let bt = self.f.ty(bv);
                let idx = self.field_index(bt, &name.name);
                let nv = self.emit(Inst::SetField(bv, idx, v), bt);
                self.assign(base, nv);
            }
            ExprKind::TupleField { base, index } => {
                let bv = self.expr(base);
                let bt = self.f.ty(bv);
                let Ty::Tuple(ts) = self.l.cx.get(bt).clone() else { return };
                let mut vals = vec![];
                for (i, t) in ts.iter().enumerate() {
                    vals.push(if i as u32 == *index { v } else { self.emit(Inst::TupleGet(bv, i as u32), *t) });
                }
                let nv = self.emit(Inst::Tuple(vals), bt);
                self.assign(base, nv);
            }
            ExprKind::Index { base, args } => {
                let bv = self.expr(base);
                let bt = self.f.ty(bv);
                let iv = self.expr(&args[0]);
                if self.map_value_ty(base).is_some() {
                    let unit = self.l.cx.common.unit;
                    self.call_inherent_mut(base, bt, "put", vec![bv, iv, v], unit);
                    return;
                }
                // Lists have a native store (a mutating library call); other collections go through the generic one.
                let nv = if matches!(self.l.cx.get(bt), Ty::Builtin(crate::types::Builtin::List, _)) {
                    self.emit(Inst::Builtin("List.set".into(), vec![bv, iv, v]), bt)
                } else {
                    self.emit(Inst::Builtin("index_set".into(), vec![bv, iv, v]), bt)
                };
                self.assign(base, nv);
            }
            _ => {}
        }
    }

    fn field_index(&self, adt_ty: TyId, name: &str) -> u32 {
        if let Ty::Adt(id, _) = self.l.cx.get(adt_ty)
            && let AdtKind::Struct(fs) = &self.l.cx.adt(*id).kind
        {
            return fs.iter().position(|f| f.name == name).unwrap_or(0) as u32;
        }
        0
    }

    // ------------------------------------------------------------ patterns

    fn bind_irrefutable(&mut self, pat: &'a Pat, v: Value, t: TyId) {
        if let PatKind::Bind(id) = &pat.kind {
            if let Some(l) = self.local(id.span) {
                self.write(Var::Local(l), v);
            }
            return;
        }
        let fail = self.new_block();
        let binds = self.test_pat(pat, v, t, fail);
        self.seal(fail);
        let here = self.cur;
        self.switch_to(fail);
        self.term(Term::Unreachable);
        self.switch_to(here);
        for (l, val) in binds {
            self.write(Var::Local(l), val);
        }
    }

    fn cmp_const(&mut self, v: Value, c: Const, t: TyId) -> Value {
        let k = self.emit(Inst::Const(c), t);
        let b = self.l.cx.common.bool;
        self.emit(Inst::Bin(sir::BinOp::Eq, v, k), b)
    }

    /// Continue in the current block when `v` matches `pat`; jump to `fail` otherwise.
    /// Returns the bindings.
    fn test_pat(&mut self, pat: &'a Pat, v: Value, t: TyId, fail: BlockId) -> Vec<(u32, Value)> {
        let mut binds = vec![];
        match &pat.kind {
            PatKind::Wild | PatKind::Error => {}
            PatKind::Bind(id) => {
                if let Some(l) = self.local(id.span) {
                    binds.push((l, v));
                }
            }
            PatKind::Lit(e) => {
                let lit = self.expr(e);
                let c = self.eq(lit, v, t);
                self.branch_or_fail(c, fail);
            }
            PatKind::Range { lo, hi, inclusive } => {
                let b = self.l.cx.common.bool;
                let lv = self.expr(lo);
                let c1 = self.emit(Inst::Bin(sir::BinOp::Ge, v, lv), b);
                self.branch_or_fail(c1, fail);
                let hv = self.expr(hi);
                let op = if *inclusive { sir::BinOp::Le } else { sir::BinOp::Lt };
                let c2 = self.emit(Inst::Bin(op, v, hv), b);
                self.branch_or_fail(c2, fail);
            }
            PatKind::Tuple(ps) => {
                let Ty::Tuple(ts) = self.l.cx.get(t).clone() else { return binds };
                for (i, (p, et)) in ps.iter().zip(ts).enumerate() {
                    let x = self.emit(Inst::TupleGet(v, i as u32), et);
                    binds.extend(self.test_pat(p, x, et, fail));
                }
            }
            PatKind::Path(path) => {
                if let Some((_, vi, _)) = self.variant_of(t, &path.last().unwrap().name) {
                    self.test_tag(v, vi, fail);
                }
            }
            PatKind::Variant { path, args } => {
                let Some((_, vi, ftys)) = self.variant_of(t, &path.last().unwrap().name) else { return binds };
                self.test_tag(v, vi, fail);
                for (i, (p, ft)) in args.iter().zip(ftys).enumerate() {
                    let x = self.emit(Inst::VariantField(v, vi, i as u32), ft);
                    binds.extend(self.test_pat(p, x, ft, fail));
                }
            }
            PatKind::Struct { path, fields, .. } => {
                let name = &path.last().unwrap().name;
                let (names, ftys, vi) = match self.l.cx.get(t).clone() {
                    Ty::Adt(id, args) => {
                        let def = self.l.cx.adt(id).clone();
                        let map: HashMap<String, TyId> = def.generics.iter().cloned().zip(args).collect();
                        match &def.kind {
                            AdtKind::Struct(fs) => {
                                let tys = fs.iter().map(|f| self.l.cx.subst(f.ty, &map)).collect::<Vec<_>>();
                                (fs.iter().map(|f| f.name.clone()).collect::<Vec<_>>(), tys, None)
                            }
                            AdtKind::Enum(vs) => {
                                let Some(i) = vs.iter().position(|x| &x.name == name) else { return binds };
                                let tys = vs[i].fields.iter().map(|f| self.l.cx.subst(f.ty, &map)).collect::<Vec<_>>();
                                (vs[i].fields.iter().map(|f| f.name.clone()).collect(), tys, Some(i as u32))
                            }
                        }
                    }
                    _ => return binds,
                };
                if let Some(vi) = vi {
                    self.test_tag(v, vi, fail);
                }
                for (fname, sub) in fields {
                    let Some(i) = names.iter().position(|n| n == &fname.name) else { continue };
                    let ft = ftys[i];
                    let x = match vi {
                        Some(vi) => self.emit(Inst::VariantField(v, vi, i as u32), ft),
                        None => self.emit(Inst::Field(v, i as u32), ft),
                    };
                    match sub {
                        Some(p) => binds.extend(self.test_pat(p, x, ft, fail)),
                        None => {
                            if let Some(l) = self.local(fname.span) {
                                binds.push((l, x));
                            }
                        }
                    }
                }
            }
            PatKind::Or(alts) => {
                // Each alternative jumps to `ok` passing its bindings in a fixed order.
                let ok = self.new_block();
                let mut order: Vec<u32> = vec![];
                let mut first = true;
                for alt in alts {
                    let next = self.new_block();
                    let bs = self.test_pat(alt, v, t, next);
                    if first {
                        order = bs.iter().map(|(l, _)| *l).collect();
                        for (_, val) in &bs {
                            let ty = self.f.ty(*val);
                            self.f.add_param(ok, ty);
                        }
                        first = false;
                    }
                    let args: Vec<Value> = order.iter().map(|l| bs.iter().find(|(x, _)| x == l).map(|(_, v)| *v).unwrap()).collect();
                    self.jump(ok, args);
                    self.seal(next);
                    self.switch_to(next);
                }
                self.jump(fail, vec![]);
                self.seal(ok);
                self.switch_to(ok);
                let params = self.f.blocks[ok.0 as usize].params.clone();
                binds.extend(order.into_iter().zip(params));
            }
        }
        binds
    }

    fn branch_or_fail(&mut self, cond: Value, fail: BlockId) {
        let ok = self.new_block();
        self.term(Term::Branch(cond, ok, vec![], fail, vec![]));
        self.seal(ok);
        self.switch_to(ok);
    }

    fn test_tag(&mut self, v: Value, vi: u32, fail: BlockId) {
        let int = self.l.cx.common.int;
        let tag = self.emit(Inst::Tag(v), int);
        let c = self.cmp_const(tag, Const::Int(vi as i128), int);
        self.branch_or_fail(c, fail);
    }

    /// Variant `name` of the enum type `t`: (adt, index, field types).
    fn variant_of(&mut self, t: TyId, name: &str) -> Option<(AdtId, u32, Vec<TyId>)> {
        let Ty::Adt(id, args) = self.l.cx.get(t).clone() else { return None };
        let def = self.l.cx.adt(id).clone();
        let (i, v) = def.variant(name)?;
        let map: HashMap<String, TyId> = def.generics.iter().cloned().zip(args).collect();
        let tys = v.fields.iter().map(|f| self.l.cx.subst(f.ty, &map)).collect();
        Some((id, i as u32, tys))
    }

    // ------------------------------------------------------------ expressions

    /// Lower e; the values it makes carry its position (`ValueData::at`).
    fn expr(&mut self, e: &'a Expr) -> Value {
        let saved = self.f.pos;
        self.f.pos = e.span.lo + 1;
        let v = self.expr_kind(e);
        self.f.pos = saved;
        v
    }

    fn expr_kind(&mut self, e: &'a Expr) -> Value {
        let t = self.ty_of(e);
        match &e.kind {
            ExprKind::Int(v) => self.emit(Inst::Const(Const::Int(*v as i128)), t),
            ExprKind::Float(v) => self.emit(Inst::Const(Const::Float(*v)), t),
            ExprKind::Bool(b) => self.emit(Inst::Const(Const::Bool(*b)), t),
            ExprKind::Char(c) => self.emit(Inst::Const(Const::Char(*c)), t),
            ExprKind::Unit | ExprKind::Error => self.unit(),
            ExprKind::Str(parts) => self.string(parts, t),
            ExprKind::Ident(n) => self.ident(e, n, t),
            ExprKind::SelfValue => self.read(Var::SelfV),
            ExprKind::SelfType => self.unit(),
            ExprKind::Tuple(es) => {
                let vs = es.iter().map(|x| self.expr(x)).collect();
                self.emit(Inst::Tuple(vs), t)
            }
            ExprKind::List(es) => {
                let vs = es.iter().map(|x| self.expr(x)).collect();
                self.emit(Inst::Builtin("list".into(), vs), t)
            }
            ExprKind::StructLit { ty, fields } => self.struct_lit(e, ty, fields, t),
            ExprKind::Unary { op, expr } => {
                let v = self.expr(expr);
                let op = match op {
                    UnOp::Neg => sir::UnOp::Neg,
                    UnOp::Not => sir::UnOp::Not,
                    UnOp::BitNot => sir::UnOp::BitNot,
                };
                self.emit(Inst::Un(op, v), t)
            }
            ExprKind::Binary { op, lhs, rhs } => self.binary(*op, lhs, rhs, t),
            ExprKind::Range { lo: Some(lo), hi: Some(hi), inclusive } if matches!(self.l.cx.get(t), Ty::Builtin(crate::types::Builtin::List, a) if a[0] == self.l.cx.common.int) => {
                let name = if *inclusive { "range_inclusive_to_list" } else { "range_to_list" };
                let item = self.l.module.items.iter().position(|i| matches!(&i.kind, ItemKind::Fn(f) if f.name.name == name)).expect("core range helpers") as u32;
                let fid = self.l.request(FnRef::Item(item), HashMap::new());
                let args = vec![self.expr(lo), self.expr(hi)];
                self.emit(Inst::Call(fid, args), t)
            }
            ExprKind::Range { lo, hi, inclusive } => {
                let mut args = vec![];
                for x in [lo, hi].into_iter().flatten() {
                    args.push(self.expr(x));
                }
                let name = match (lo.is_some(), hi.is_some(), inclusive) {
                    (true, true, false) => "range",
                    (true, true, true) => "range_inclusive",
                    (true, false, _) => "range_from",
                    (false, true, false) => "range_to",
                    _ => "range_to_inclusive",
                };
                self.emit(Inst::Builtin(name.into(), args), t)
            }
            ExprKind::Call { callee, args } => self.call(e, callee, args, t),
            ExprKind::Index { base, .. } if matches!(&base.kind, ExprKind::Ident(n) if n == "type_info") && matches!(self.l.res.uses.get(&base.span.lo), Some(Def::Builtin)) => {
                match self.l.cx.get(t).clone() {
                    Ty::Adt(_, a) => self.type_info_value(a[0]),
                    _ => self.unit(),
                }
            }
            ExprKind::Index { base, args } => {
                let bt = self.ty_of(base);
                if let Ty::Adt(..) = self.l.cx.get(bt)
                    && let Some((i, map)) = self.l.find_impl(bt, "Index", "index")
                {
                    let fid = self.l.request(FnRef::Impl(i as u32, "index".into()), map);
                    let bv = self.expr(base);
                    let iv = self.expr(&args[0]);
                    return self.emit(Inst::Call(fid, vec![bv, iv]), t);
                }
                let bv = self.expr(base);
                let bytes = matches!(self.l.cx.get(bt), Ty::Bytes);
                // `x[a..b]`: bounds directly, no range value; open ends are 0 and the length.
                if let Some(ExprKind::Range { lo, hi, inclusive }) = args.first().map(|a| &a.kind) {
                    let int = self.l.cx.common.int;
                    let lo = match lo {
                        Some(e) => self.expr(e),
                        None => self.emit(Inst::Const(Const::Int(0)), int),
                    };
                    let hi = match hi {
                        Some(e) if *inclusive => {
                            let h = self.expr(e);
                            let one = self.emit(Inst::Const(Const::Int(1)), int);
                            self.emit(Inst::Bin(sir::BinOp::Add, h, one), int)
                        }
                        Some(e) => self.expr(e),
                        None => self.emit(Inst::Builtin(if bytes { "Bytes.len" } else { "len" }.into(), vec![bv]), int),
                    };
                    return self.emit(Inst::Builtin(if bytes { "Bytes.slice" } else { "slice" }.into(), vec![bv, lo, hi]), t);
                }
                let mut vs = vec![bv];
                vs.extend(args.iter().map(|a| self.expr(a)));
                self.emit(Inst::Builtin(if bytes { "Bytes.byte_at" } else { "index" }.into(), vs), t)
            }
            ExprKind::Field { base, name } => self.field(base, name, t),
            ExprKind::TupleField { base, index } => {
                let v = self.expr(base);
                self.emit(Inst::TupleGet(v, *index), t)
            }
            ExprKind::Try(inner) => self.try_(e, inner, t),
            ExprKind::If { cond, then, else_ } => self.if_(cond, then, else_.as_deref(), t),
            ExprKind::Match { scrutinee, arms } => self.match_(scrutinee, arms, t),
            ExprKind::For { pat, iter, body } => {
                self.for_(pat, iter, body);
                self.unit()
            }
            ExprKind::While { cond, body } => {
                let header = self.new_block();
                let bodyb = self.new_block();
                let exit = self.new_block();
                self.jump(header, vec![]);
                self.switch_to(header);
                let c = self.expr(cond);
                self.term(Term::Branch(c, bodyb, vec![], exit, vec![]));
                self.seal(bodyb);
                self.switch_to(bodyb);
                self.loop_body(body, exit, header, false);
                self.jump(header, vec![]);
                self.seal(header);
                self.seal(exit);
                self.switch_to(exit);
                self.unit()
            }
            ExprKind::Loop(body) => {
                let header = self.new_block();
                let exit = self.new_block();
                let has_value = !self.is_unit(t);
                if has_value {
                    self.f.add_param(exit, t);
                }
                self.jump(header, vec![]);
                self.switch_to(header);
                self.loop_body(body, exit, header, has_value);
                self.jump(header, vec![]);
                self.seal(header);
                self.seal(exit);
                self.switch_to(exit);
                if has_value { self.f.blocks[exit.0 as usize].params[0] } else { self.unit() }
            }
            ExprKind::Block(b) | ExprKind::Unsafe(b) => self.block(b),
            ExprKind::With { value, body, .. } => {
                self.expr(value);
                self.block(body)
            }
            ExprKind::Comptime(x) => match crate::ast::reflect_loop(x) {
                Some((pat, base, which, body)) => self.reflect_for(pat, base, which, body, t),
                None => self.comptime(x, e.span, t),
            },
            ExprKind::Closure { params, body, .. } => self.closure(e, params, body, t),
            ExprKind::Return(v) => {
                let val = match v {
                    Some(x) => self.expr(x),
                    None => self.unit(),
                };
                self.ret(val);
                self.unit()
            }
            ExprKind::Break(v) => {
                let val = v.as_ref().map(|x| self.expr(x));
                if let Some(lp) = self.loops.last() {
                    let (brk, has_value, depth) = (lp.brk, lp.has_value, lp.defer_depth);
                    self.run_defers(depth);
                    let args = match (has_value, val) {
                        (true, Some(v)) => vec![v],
                        (true, None) => vec![self.unit()],
                        _ => vec![],
                    };
                    self.jump(brk, args);
                }
                self.unit()
            }
            ExprKind::Continue => {
                if let Some(lp) = self.loops.last() {
                    let (cont, depth) = (lp.cont, lp.defer_depth);
                    self.run_defers(depth);
                    self.jump(cont, vec![]);
                }
                self.unit()
            }
        }
    }

    fn loop_body(&mut self, body: &'a Block, brk: BlockId, cont: BlockId, has_value: bool) {
        self.loops.push(LoopCtx { brk, cont, has_value, defer_depth: self.defers.len() });
        self.block(body);
        self.loops.pop();
    }

    fn string(&mut self, parts: &'a [StrPart], t: TyId) -> Value {
        if let [StrPart::Lit(s)] = parts {
            return self.emit(Inst::Const(Const::Str(s.clone())), t);
        }
        let mut vals = vec![];
        for p in parts {
            match p {
                StrPart::Lit(s) => vals.push(self.emit(Inst::Const(Const::Str(s.clone())), t)),
                StrPart::Expr(x) => {
                    let v = self.expr(x);
                    let vt = self.f.ty(v);
                    vals.push(if matches!(self.l.cx.get(vt), Ty::Str) { v } else { self.show(v, vt, t) });
                }
            }
        }
        self.emit(Inst::Builtin("concat".into(), vals), t)
    }

    /// `v.show()`: a user impl if there is one, otherwise the built-in rendering.
    fn show(&mut self, v: Value, vt: TyId, str_ty: TyId) -> Value {
        if let Some((i, map)) = self.l.find_impl(vt, "Show", "show") {
            let fid = self.l.request(FnRef::Impl(i as u32, "show".into()), map);
            return self.emit(Inst::Call(fid, vec![v]), str_ty);
        }
        // Text is itself; lists, tuples, structs and enums go through the library's derived forms.
        match self.l.cx.get(vt).clone() {
            Ty::Str => return v,
            Ty::Unit => return self.emit(Inst::Const(Const::Str("()".into())), str_ty),
            Ty::Builtin(Builtin::List, a) => return self.call_str_fn("of_items", a[0], v, str_ty),
            Ty::Tuple(_) => return self.call_str_fn("of_tuple", vt, v, str_ty),
            Ty::Adt(id, _) => {
                let f = if matches!(self.l.cx.adt(id).kind, AdtKind::Enum(_)) { "of_variant" } else { "of_struct" };
                return self.call_str_fn(f, vt, v, str_ty);
            }
            _ => {}
        }
        self.emit(Inst::Builtin("show".into(), vec![v]), str_ty)
    }

    fn ident(&mut self, e: &'a Expr, n: &str, t: TyId) -> Value {
        match self.l.res.uses.get(&e.span.lo).copied() {
            Some(Def::Local(l)) => {
                let lt = self.local_ty(l);
                self.var_ty.entry(Var::Local(l)).or_insert(lt);
                self.read(Var::Local(l))
            }
            Some(Def::Item(i)) => match &self.l.module.items[i as usize].kind {
                ItemKind::Const(_) => match self.l.const_fn(n) {
                    Some(fid) => self.emit(Inst::Call(fid, vec![]), t),
                    None => self.unit(),
                },
                ItemKind::Fn(_) => {
                    let fid = self.item_instance(i, e, t);
                    self.emit(Inst::Closure(fid, vec![]), t)
                }
                _ => self.emit(Inst::Builtin(format!("value:{n}"), vec![]), t),
            },
            Some(Def::Builtin) if n == "none" => {
                let opt = self.l.cx.opt;
                self.emit(Inst::Variant(opt, 1, vec![]), t)
            }
            _ => self.emit(Inst::Builtin(format!("value:{n}"), vec![]), t),
        }
    }

    /// Instance of a top-level function, with type arguments deduced from its use-site type.
    fn item_instance(&mut self, item: u32, at: &Expr, fn_ty: TyId) -> FuncId {
        let ItemKind::Fn(d) = &self.l.module.items[item as usize].kind else { unreachable!() };
        let sig = self.l.cx.fns[&d.name.name].clone();
        let mut map = HashMap::new();
        // Explicit generic arguments first: `size[T]()` has no other trace of `T`.
        if let ExprKind::Index { args, .. } = &at.kind {
            for (g, a) in sig.generics.iter().zip(args) {
                if let Some(&t) = self.l.tr.expr_types.get(&(a.span.lo, a.span.hi)) {
                    let t = self.ty(t);
                    map.insert(g.name.clone(), t);
                }
            }
        }
        if !sig.generics.is_empty()
            && let Ty::Fn { params, ret, .. } = self.l.cx.get(fn_ty).clone()
        {
            for (p, c) in sig.params.iter().zip(params) {
                match_ty(self.l.cx, p.ty, c, &mut map);
            }
            match_ty(self.l.cx, sig.ret, ret, &mut map);
        }
        map.retain(|k, _| sig.generics.iter().any(|g| &g.name == k));
        self.l.request(FnRef::Item(item), map)
    }

    fn struct_lit(&mut self, e: &'a Expr, ty: &'a Expr, fields: &'a [FieldInit], t: TyId) -> Value {
        let Ty::Adt(id, args) = self.l.cx.get(t).clone() else { return self.unit() };
        let def = self.l.cx.adt(id).clone();
        let mut given: HashMap<&str, Value> = HashMap::new();
        for f in fields {
            let v = match &f.value {
                Some(x) => self.expr(x),
                None => match self.local(f.name.span) {
                    Some(l) => self.read(Var::Local(l)),
                    None => self.unit(),
                },
            };
            given.insert(f.name.name.as_str(), v);
        }
        let _ = (e, args);
        match &def.kind {
            AdtKind::Struct(fs) => {
                let vals: Vec<Value> = fs.iter().map(|f| given.get(f.name.as_str()).copied()).collect::<Option<Vec<_>>>().unwrap_or_default();
                let v = self.emit(Inst::Struct(id, vals), t);
                self.invariants(&def.name, fs, v);
                v
            }
            AdtKind::Enum(vs) => {
                let vname = match &ty.kind {
                    ExprKind::Field { name, .. } => name.name.as_str(),
                    _ => "",
                };
                let Some(vi) = vs.iter().position(|x| x.name == vname) else { return self.unit() };
                let vals: Vec<Value> = vs[vi].fields.iter().filter_map(|f| given.get(f.name.as_str()).copied()).collect();
                self.emit(Inst::Variant(id, vi as u32, vals), t)
            }
        }
    }

    /// Check the invariants of a freshly built struct value.
    fn invariants(&mut self, name: &str, fields: &[FieldDef], v: Value) {
        if !self.l.opts.contracts {
            return;
        }
        let Some(sd) = self.l.module.items.iter().find_map(|i| match &i.kind {
            ItemKind::Struct(s) if s.name.name == name => Some(s),
            _ => None,
        }) else {
            return;
        };
        for (k, inv) in sd.invariants.iter().enumerate() {
            // Field names inside an invariant are locals bound by the resolver.
            let mut ids = vec![];
            collect_locals(inv, self.l.res, &mut ids);
            for l in ids {
                let lname = self.l.res.locals[l as usize].name.clone();
                if let Some(i) = fields.iter().position(|f| f.name == lname) {
                    let ft = self.f.ty(v);
                    let fty = match self.l.cx.get(ft).clone() {
                        Ty::Adt(id, args) => {
                            let def = self.l.cx.adt(id).clone();
                            let map: HashMap<String, TyId> = def.generics.iter().cloned().zip(args).collect();
                            self.l.cx.subst(fields[i].ty, &map)
                        }
                        _ => fields[i].ty,
                    };
                    let x = self.emit(Inst::Field(v, i as u32), fty);
                    self.write(Var::Local(l), x);
                }
            }
            let c = self.expr(inv);
            self.check(c, format!("invariant #{} of `{name}` failed", k + 1));
        }
    }

    fn eq(&mut self, a: Value, b: Value, t: TyId) -> Value {
        let bool_t = self.l.cx.common.bool;
        match self.l.cx.get(t) {
            Ty::Int(_) | Ty::Float(_) | Ty::Bool | Ty::Char | Ty::Unit => self.emit(Inst::Bin(sir::BinOp::Eq, a, b), bool_t),
            _ => {
                if let Some((i, map)) = self.l.find_impl(t, "Eq", "eq") {
                    let fid = self.l.request(FnRef::Impl(i as u32, "eq".into()), map);
                    return self.emit(Inst::Call(fid, vec![a, b]), bool_t);
                }
                // Tuples, structs and enums compare field by field.
                if matches!(self.l.cx.get(t), Ty::Tuple(_) | Ty::Adt(..)) {
                    let fid = self.l.eq_function(t);
                    return self.emit(Inst::Call(fid, vec![a, b]), bool_t);
                }
                self.emit(Inst::Builtin("eq".into(), vec![a, b]), bool_t)
            }
        }
    }

    /// Return 0 or 2 from the current function when `x` is less or greater than `y`, else go on.
    /// Numbers, booleans and characters compare directly, everything else through `order_of`.
    fn cmp_or_ret(&mut self, x: Value, y: Value, ft: TyId) {
        let bool_t = self.l.cx.common.bool;
        let int = self.l.cx.common.int;
        match self.l.cx.get(ft) {
            Ty::Int(_) | Ty::Float(_) | Ty::Bool | Ty::Char => {
                for (op, k) in [(sir::BinOp::Lt, 0), (sir::BinOp::Gt, 2)] {
                    let c = self.emit(Inst::Bin(op, x, y), bool_t);
                    let hit = self.new_block();
                    let next = self.new_block();
                    self.term(Term::Branch(c, hit, vec![], next, vec![]));
                    self.seal(hit);
                    self.switch_to(hit);
                    let r = self.emit(Inst::Const(Const::Int(k)), int);
                    self.ret(r);
                    self.seal(next);
                    self.switch_to(next);
                }
            }
            Ty::Unit => {}
            _ => {
                let c = self.order_of(x, y, ft);
                let one = self.emit(Inst::Const(Const::Int(1)), int);
                let ne = self.emit(Inst::Bin(sir::BinOp::Ne, c, one), bool_t);
                let hit = self.new_block();
                let next = self.new_block();
                self.term(Term::Branch(ne, hit, vec![], next, vec![]));
                self.seal(hit);
                self.switch_to(hit);
                self.ret(c);
                self.seal(next);
                self.switch_to(next);
            }
        }
    }

    /// The order of `a` and `b` (of type `at`) as the tag of `Order`: 0, 1 or 2. A user `Ord` impl
    /// decides when there is one; tuples, structs and enums compare field by field, lists element by
    /// element, text by the built-in comparison.
    fn order_of(&mut self, a: Value, b: Value, at: TyId) -> Value {
        let int = self.l.cx.common.int;
        match self.l.find_impl(at, "Ord", "cmp") {
            Some((i, map)) => {
                let fid = self.l.request(FnRef::Impl(i as u32, "cmp".into()), map);
                let ot = match self.l.cx.adt_by_name.get("Order").copied() {
                    Some(id) => self.l.cx.intern(Ty::Adt(id, vec![])),
                    None => int,
                };
                let o = self.emit(Inst::Call(fid, vec![a, b]), ot);
                self.emit(Inst::Tag(o), int)
            }
            None => match self.l.cx.get(at) {
                Ty::Tuple(_) | Ty::Adt(..) => {
                    let fid = self.l.cmp_function(at);
                    self.emit(Inst::Call(fid, vec![a, b]), int)
                }
                Ty::Builtin(Builtin::List, _) => self.call_inherent(at, "cmp_items", vec![a, b], int),
                _ => self.emit(Inst::Builtin("cmp".into(), vec![a, b]), int),
            },
        }
    }

    /// The inherent method `method` for `self_ty` when that is a `List[Int]`.
    fn int_list_special(&mut self, self_ty: TyId, method: &str) -> Option<(usize, HashMap<String, TyId>)> {
        let int = self.l.cx.common.int;
        match self.l.cx.get(self_ty).clone() {
            Ty::Builtin(Builtin::List, a) if a.len() == 1 && a[0] == int => self.l.find_inherent(self_ty, method),
            _ => None,
        }
    }

    /// A hash of `v` (of type `t`) as an `Int`; values that are `==` hash alike. Numbers, characters,
    /// text, lists, tuples, structs and enums hash by content. A type with an `Eq` impl of its own, and
    /// types that cannot be compared (closures, pointers), hash to 0: a `Map` stays correct but slow.
    fn hash_value(&mut self, v: Value, t: TyId) -> Value {
        let int = self.l.cx.common.int;
        match self.l.cx.get(t).clone() {
            Ty::Int(IntTy::I64) => self.call_inherent(int, "hash_int", vec![v], int),
            Ty::Int(IntTy::U64) => {
                let sh = self.emit(Inst::Const(Const::Int(32)), t);
                let mask = self.emit(Inst::Const(Const::Int(0xFFFF_FFFF)), t);
                let hi = self.emit(Inst::Bin(sir::BinOp::Shr, v, sh), t);
                let lo = self.emit(Inst::Bin(sir::BinOp::And, v, mask), t);
                let hi = self.emit(Inst::Builtin("U64.to".into(), vec![hi]), int);
                let lo = self.emit(Inst::Builtin("U64.to".into(), vec![lo]), int);
                let a = self.call_inherent(int, "hash_int", vec![lo], int);
                self.call_inherent(int, "hash_mix", vec![a, hi], int)
            }
            Ty::Int(it) => {
                let x = self.emit(Inst::Builtin(format!("{}.to", it.name()), vec![v]), int);
                self.call_inherent(int, "hash_int", vec![x], int)
            }
            Ty::Char => {
                let x = self.emit(Inst::Builtin("Char.code".into(), vec![v]), int);
                self.call_inherent(int, "hash_int", vec![x], int)
            }
            Ty::Bool => self.call_inherent(int, "hash_bool", vec![v], int),
            Ty::Float(ft) => {
                let (bits, f) = if ft == FloatTy::F32 { ("F32.bits", "hash_f32") } else { ("Float.bits", "hash_f64") };
                let x = self.emit(Inst::Builtin(bits.into(), vec![v]), int);
                self.call_inherent(int, f, vec![x], int)
            }
            Ty::Str => self.call_inherent(int, "hash_str", vec![v], int),
            Ty::Builtin(Builtin::List, _) => self.call_inherent(t, "hash_items", vec![v], int),
            Ty::Tuple(_) => {
                let fid = self.l.hash_function(t);
                self.emit(Inst::Call(fid, vec![v]), int)
            }
            Ty::Adt(..) => {
                if self.l.find_impl(t, "Eq", "eq").is_some() {
                    return self.emit(Inst::Const(Const::Int(0)), int);
                }
                let fid = self.l.hash_function(t);
                self.emit(Inst::Call(fid, vec![v]), int)
            }
            _ => self.emit(Inst::Const(Const::Int(0)), int),
        }
    }

    /// Call the library method `method` of the inherent impl for `self_ty` (`Str.repeat`, `List.plus`, ...).
    fn call_inherent(&mut self, self_ty: TyId, method: &str, args: Vec<Value>, t: TyId) -> Value {
        let (i, map) = self.l.find_inherent(self_ty, method).unwrap_or_else(|| panic!("std method {method} missing"));
        let fid = self.l.request(FnRef::Impl(i as u32, method.into()), map);
        self.emit(Inst::Call(fid, args), t)
    }

    /// Like `call_inherent` for a `mut self` method: the updated receiver is written back to `place`.
    fn call_inherent_mut(&mut self, place: &'a Expr, self_ty: TyId, method: &str, args: Vec<Value>, ret: TyId) -> Value {
        let tt = self.l.cx.intern(Ty::Tuple(vec![ret, self_ty]));
        let r = self.call_inherent(self_ty, method, args, tt);
        let out = self.emit(Inst::TupleGet(r, 0), ret);
        let nv = self.emit(Inst::TupleGet(r, 1), self_ty);
        self.assign(place, nv);
        out
    }

    /// The value type when `base` is a `Map`.
    fn map_value_ty(&mut self, base: &Expr) -> Option<TyId> {
        let bt = self.ty_of(base);
        match self.l.cx.get(bt).clone() {
            Ty::Adt(id, args) if self.l.cx.adt(id).name == "Map" && self.l.cx.adt(id).item.is_some() && args.len() == 2 => Some(args[1]),
            _ => None,
        }
    }

    /// The `Default` value of a type, for `m[k] += d` on a missing key.
    fn default_value(&mut self, t: TyId) -> Value {
        match self.l.cx.get(t).clone() {
            Ty::Int(_) => self.emit(Inst::Const(Const::Int(0)), t),
            Ty::Float(_) => self.emit(Inst::Const(Const::Float(0.0)), t),
            Ty::Bool => self.emit(Inst::Const(Const::Bool(false)), t),
            Ty::Char => self.emit(Inst::Const(Const::Char('\u{0}')), t),
            Ty::Str => self.emit(Inst::Const(Const::Str(String::new())), t),
            Ty::Unit => self.emit(Inst::Const(Const::Unit), t),
            Ty::Tuple(ts) => {
                let vs = ts.iter().map(|x| self.default_value(*x)).collect();
                self.emit(Inst::Tuple(vs), t)
            }
            Ty::Builtin(Builtin::List, _) => self.emit(Inst::Builtin("list".into(), vec![]), t),
            Ty::Bytes => {
                let int = self.l.cx.common.int;
                let lt = self.l.cx.intern(Ty::Builtin(Builtin::List, vec![int]));
                let empty = self.emit(Inst::Builtin("list".into(), vec![]), lt);
                self.emit(Inst::Builtin("Bytes.of".into(), vec![empty]), t)
            }
            Ty::Adt(id, _) if id == self.l.cx.opt => self.emit(Inst::Variant(id, 1, vec![]), t),
            _ => self.emit(Inst::Builtin("Default.default".into(), vec![]), t),
        }
    }

    fn arith(&mut self, op: ast::BinOp, a: Value, b: Value, t: TyId) -> Value {
        // Python-style operators on library types: `Str + Str`, `List + List`, `Str * Int`, `Int * List`, `a ** n`.
        let (at, bt) = (self.f.ty(a), self.f.ty(b));
        // SIMD vectors: lane-wise operations of the backend (`I64x2.add`, ...).
        if let Some(lane) = self.l.cx.vector(at) {
            let m = match op {
                ast::BinOp::Add => "add",
                ast::BinOp::Sub => "sub",
                ast::BinOp::Mul => "mul",
                ast::BinOp::Div => "div",
                ast::BinOp::BitAnd => "and",
                ast::BinOp::BitOr => "or",
                _ => "xor",
            };
            return self.emit(Inst::Builtin(format!("{}.{m}", lane.name()), vec![a, b]), t);
        }
        let kind = |l: &Self, t: TyId| match l.l.cx.get(t) {
            Ty::Str => 1,
            Ty::Builtin(Builtin::List, _) => 2,
            Ty::Int(IntTy::I64) => 3,
            Ty::Float(FloatTy::F64) => 4,
            _ => 0,
        };
        match (op, kind(self, at), kind(self, bt)) {
            (ast::BinOp::Add, 1, 1) => return self.emit(Inst::Builtin("concat".into(), vec![a, b]), t),
            (ast::BinOp::Add, 2, 2) => return self.call_inherent(at, "plus", vec![a, b], t),
            (ast::BinOp::Mul, 1, 3) => return self.call_inherent(at, "repeat", vec![a, b], t),
            (ast::BinOp::Mul, 3, 1) => return self.call_inherent(bt, "repeat", vec![b, a], t),
            (ast::BinOp::Mul, 2, 3) => return self.call_inherent(at, "times", vec![a, b], t),
            (ast::BinOp::Mul, 3, 2) => return self.call_inherent(bt, "times", vec![b, a], t),
            (ast::BinOp::Pow, 3, _) => return self.call_inherent(at, "pow", vec![a, b], t),
            (ast::BinOp::Pow, 4, _) => return self.call_inherent(at, "powi", vec![a, b], t),
            _ => {}
        }
        let sop = match op {
            ast::BinOp::Add => sir::BinOp::Add,
            ast::BinOp::Sub => sir::BinOp::Sub,
            ast::BinOp::Mul => sir::BinOp::Mul,
            ast::BinOp::Div => sir::BinOp::Div,
            ast::BinOp::Rem => sir::BinOp::Rem,
            ast::BinOp::BitAnd => sir::BinOp::And,
            ast::BinOp::BitOr => sir::BinOp::Or,
            ast::BinOp::BitXor => sir::BinOp::Xor,
            ast::BinOp::Shl => sir::BinOp::Shl,
            _ => sir::BinOp::Shr,
        };
        if let Ty::Adt(..) = self.l.cx.get(t) {
            let (tr, m) = match op {
                ast::BinOp::Add => ("Add", "add"),
                ast::BinOp::Sub => ("Sub", "sub"),
                ast::BinOp::Mul => ("Mul", "mul"),
                ast::BinOp::Div => ("Div", "div"),
                _ => ("Rem", "rem"),
            };
            if let Some((i, map)) = self.l.find_impl(t, tr, m) {
                let fid = self.l.request(FnRef::Impl(i as u32, m.into()), map);
                return self.emit(Inst::Call(fid, vec![a, b]), t);
            }
        }
        self.emit(Inst::Bin(sop, a, b), t)
    }

    fn binary(&mut self, op: ast::BinOp, lhs: &'a Expr, rhs: &'a Expr, t: TyId) -> Value {
        let bool_t = self.l.cx.common.bool;
        match op {
            ast::BinOp::And | ast::BinOp::Or => {
                let a = self.expr(lhs);
                let rb = self.new_block();
                let join = self.new_block();
                let p = self.f.add_param(join, bool_t);
                if op == ast::BinOp::And {
                    self.term(Term::Branch(a, rb, vec![], join, vec![a]));
                } else {
                    self.term(Term::Branch(a, join, vec![a], rb, vec![]));
                }
                self.seal(rb);
                self.switch_to(rb);
                let b = self.expr(rhs);
                self.jump(join, vec![b]);
                self.seal(join);
                self.switch_to(join);
                p
            }
            ast::BinOp::Eq | ast::BinOp::Ne | ast::BinOp::Lt | ast::BinOp::Le | ast::BinOp::Gt | ast::BinOp::Ge => {
                let a = self.expr(lhs);
                let b = self.expr(rhs);
                let at = self.f.ty(a);
                let prim = matches!(self.l.cx.get(at), Ty::Int(_) | Ty::Float(_) | Ty::Bool | Ty::Char);
                if prim {
                    let sop = match op {
                        ast::BinOp::Eq => sir::BinOp::Eq,
                        ast::BinOp::Ne => sir::BinOp::Ne,
                        ast::BinOp::Lt => sir::BinOp::Lt,
                        ast::BinOp::Le => sir::BinOp::Le,
                        ast::BinOp::Gt => sir::BinOp::Gt,
                        _ => sir::BinOp::Ge,
                    };
                    return self.emit(Inst::Bin(sop, a, b), bool_t);
                }
                if matches!(op, ast::BinOp::Eq | ast::BinOp::Ne) {
                    let r = self.eq(a, b, at);
                    return if op == ast::BinOp::Ne { self.emit(Inst::Un(sir::UnOp::Not, r), bool_t) } else { r };
                }
                // Ordering through `Ord.cmp`, which returns `Order` (Less = 0, Equal = 1, Greater = 2).
                let int = self.l.cx.common.int;
                let order = self.order_of(a, b, at);
                let (k, sop) = match op {
                    ast::BinOp::Lt => (0, sir::BinOp::Eq),
                    ast::BinOp::Le => (2, sir::BinOp::Ne),
                    ast::BinOp::Gt => (2, sir::BinOp::Eq),
                    _ => (0, sir::BinOp::Ne),
                };
                let kv = self.emit(Inst::Const(Const::Int(k)), int);
                self.emit(Inst::Bin(sop, order, kv), bool_t)
            }
            _ => {
                let a = self.expr(lhs);
                let b = self.expr(rhs);
                self.arith(op, a, b, t)
            }
        }
    }

    /// `Int.flat_key(x)` is known when the program is lowered: whether the type of `x` is a number, boolean,
    /// character or text, whose order the native code compares.
    fn flat_key_cond(&mut self, cond: &'a Expr) -> Option<bool> {
        if let ExprKind::Call { callee, args } = &cond.kind
            && args.len() == 1
            && let ExprKind::Field { base, name } = &callee.kind
            && name.name == "flat_key"
            && matches!(&base.kind, ExprKind::Ident(i) if i == "Int")
        {
            let at = self.ty_of(&args[0].expr);
            return Some(matches!(self.l.cx.get(at), Ty::Int(_) | Ty::Float(_) | Ty::Bool | Ty::Char | Ty::Str | Ty::Unit));
        }
        None
    }

    fn if_(&mut self, cond: &'a Expr, then: &'a Block, els: Option<&'a Expr>, t: TyId) -> Value {
        // Only the branch that runs is lowered when the condition is known: the other one may use
        // operations the native code does not have for the type (the order of tuples, say).
        if let Some(flat) = self.flat_key_cond(cond) {
            let has_value = !self.is_unit(t);
            let v = if flat {
                self.block(then)
            } else {
                match els {
                    Some(x) => self.expr(x),
                    None => self.unit(),
                }
            };
            return if has_value { v } else { self.unit() };
        }
        let c = self.expr(cond);
        let tb = self.new_block();
        let eb = self.new_block();
        let join = self.new_block();
        let has_value = !self.is_unit(t);
        let p = if has_value { Some(self.f.add_param(join, t)) } else { None };
        self.term(Term::Branch(c, tb, vec![], eb, vec![]));
        self.seal(tb);
        self.seal(eb);
        self.switch_to(tb);
        let tv = self.block(then);
        self.jump(join, if has_value { vec![tv] } else { vec![] });
        self.switch_to(eb);
        let ev = match els {
            Some(x) => self.expr(x),
            None => self.unit(),
        };
        self.jump(join, if has_value { vec![ev] } else { vec![] });
        self.seal(join);
        self.switch_to(join);
        match p {
            Some(p) => p,
            None => self.unit(),
        }
    }

    fn match_(&mut self, scrutinee: &'a Expr, arms: &'a [Arm], t: TyId) -> Value {
        let sv = self.expr(scrutinee);
        let st = self.f.ty(sv);
        let join = self.new_block();
        let has_value = !self.is_unit(t);
        let p = if has_value { Some(self.f.add_param(join, t)) } else { None };
        for arm in arms {
            let next = self.new_block();
            let binds = self.test_pat(&arm.pat, sv, st, next);
            for (l, v) in &binds {
                self.write(Var::Local(*l), *v);
            }
            if let Some(g) = &arm.guard {
                let gv = self.expr(g);
                self.branch_or_fail(gv, next);
            }
            let v = self.expr(&arm.body);
            self.jump(join, if has_value { vec![v] } else { vec![] });
            self.seal(next);
            self.switch_to(next);
        }
        // Exhaustiveness was checked; falling through is impossible.
        self.term(Term::Unreachable);
        self.seal(join);
        self.switch_to(join);
        match p {
            Some(p) => p,
            None => self.unit(),
        }
    }

    fn temp(&mut self) -> Var {
        self.temps += 1;
        Var::Temp(self.temps)
    }

    fn for_(&mut self, pat: &'a Pat, iter: &'a Expr, body: &'a Block) {
        let int = self.l.cx.common.int;
        let bool_t = self.l.cx.common.bool;
        let it = self.ty_of(iter);
        let elem_t = match self.l.cx.get(it).clone() {
            Ty::Builtin(_, a) if !a.is_empty() => a[0],
            Ty::Str => self.l.cx.common.char,
            Ty::Bytes => self.l.cx.common.int,
            _ => self.l.cx.common.error,
        };
        // User iterators: `while let some(x) = it.next()`.
        if let Ty::Adt(..) = self.l.cx.get(it)
            && let Some((i, map)) = self.l.find_impl(it, "Iter", "next")
        {
            let fid = self.l.request(FnRef::Impl(i as u32, "next".into()), map);
            let state = self.temp();
            let iv = self.expr(iter);
            self.write(state, iv);
            let header = self.new_block();
            let exit = self.new_block();
            self.jump(header, vec![]);
            self.switch_to(header);
            let cur = self.read(state);
            let ret_t = self.ty_of(iter);
            let opt_elem = self.find_iter_elem(fid);
            let pair_t = self.l.cx.intern(Ty::Tuple(vec![opt_elem, ret_t]));
            let r = self.emit(Inst::Call(fid, vec![cur]), pair_t);
            let o = self.emit(Inst::TupleGet(r, 0), opt_elem);
            let ns = self.emit(Inst::TupleGet(r, 1), ret_t);
            self.write(state, ns);
            let tag = self.emit(Inst::Tag(o), int);
            let is_some = self.cmp_const(tag, Const::Int(0), int);
            let bodyb = self.new_block();
            self.term(Term::Branch(is_some, bodyb, vec![], exit, vec![]));
            self.seal(bodyb);
            self.switch_to(bodyb);
            let et = match self.l.cx.get(opt_elem).clone() {
                Ty::Adt(_, a) if !a.is_empty() => a[0],
                _ => self.l.cx.common.error,
            };
            let x = self.emit(Inst::VariantField(o, 0, 0), et);
            self.bind_irrefutable(pat, x, et);
            self.loop_body(body, exit, header, false);
            self.jump(header, vec![]);
            self.seal(header);
            self.seal(exit);
            self.switch_to(exit);
            return;
        }
        // Counting loop: ranges directly, other collections by index.
        let counter = self.temp();
        let (start, end, inclusive, coll) = match &iter.kind {
            ExprKind::Range { lo: Some(lo), hi: Some(hi), inclusive } => {
                let a = self.expr(lo);
                let b = self.expr(hi);
                (a, b, *inclusive, None)
            }
            _ => {
                let c = self.expr(iter);
                let zero = self.emit(Inst::Const(Const::Int(0)), int);
                let len = if matches!(self.l.cx.get(it), Ty::Bytes) { "Bytes.len" } else { "len" };
                let n = self.emit(Inst::Builtin(len.into(), vec![c]), int);
                (zero, n, false, Some(c))
            }
        };
        let ct = self.f.ty(start);
        self.write(counter, start);
        let header = self.new_block();
        let bodyb = self.new_block();
        let latch = self.new_block();
        let exit = self.new_block();
        self.jump(header, vec![]);
        self.switch_to(header);
        let i = self.read(counter);
        let op = if inclusive { sir::BinOp::Le } else { sir::BinOp::Lt };
        let c = self.emit(Inst::Bin(op, i, end), bool_t);
        self.term(Term::Branch(c, bodyb, vec![], exit, vec![]));
        self.seal(bodyb);
        self.switch_to(bodyb);
        let x = match coll {
            Some(cv) if matches!(self.l.cx.get(it), Ty::Bytes) => self.emit(Inst::Builtin("Bytes.byte_at".into(), vec![cv, i]), elem_t),
            Some(cv) => self.emit(Inst::Builtin("index".into(), vec![cv, i]), elem_t),
            None => i,
        };
        let xt = self.f.ty(x);
        self.bind_irrefutable(pat, x, xt);
        if inclusive {
            // `a..=MAX` must stop without overflowing the counter.
            let done = self.new_block();
            let cont = self.new_block();
            self.loop_body(body, exit, latch, false);
            self.jump(latch, vec![]);
            self.seal(latch);
            self.switch_to(latch);
            let i2 = self.read(counter);
            let at_end = self.emit(Inst::Bin(sir::BinOp::Eq, i2, end), bool_t);
            self.term(Term::Branch(at_end, done, vec![], cont, vec![]));
            self.seal(done);
            self.seal(cont);
            self.switch_to(done);
            self.jump(exit, vec![]);
            self.switch_to(cont);
            let one = self.emit(Inst::Const(Const::Int(1)), ct);
            let next = self.emit(Inst::Bin(sir::BinOp::Add, i2, one), ct);
            self.write(counter, next);
            self.jump(header, vec![]);
        } else {
            self.loop_body(body, exit, latch, false);
            self.jump(latch, vec![]);
            self.seal(latch);
            self.switch_to(latch);
            let i2 = self.read(counter);
            let one = self.emit(Inst::Const(Const::Int(1)), ct);
            let next = self.emit(Inst::Bin(sir::BinOp::Add, i2, one), ct);
            self.write(counter, next);
            self.jump(header, vec![]);
        }
        self.seal(header);
        self.seal(exit);
        self.switch_to(exit);
    }

    /// Return type `Opt[T]` of an `Iter.next` instance.
    fn find_iter_elem(&mut self, fid: FuncId) -> TyId {
        // The instance may not be lowered yet: compute from the impl signature instead.
        let key = self.l.instances.iter().find(|(_, v)| **v == fid).map(|(k, _)| k.clone());
        if let Some(InstKey { f: FnRef::Impl(i, _), subst }) = key {
            let map: HashMap<String, TyId> = subst.into_iter().collect();
            if let Some(sig) = self.l.cx.impls[i as usize].methods.iter().find(|m| m.name == "next").cloned() {
                return self.l.cx.subst(sig.ret, &map);
            }
        }
        self.l.cx.common.error
    }

    fn try_(&mut self, e: &'a Expr, inner: &'a Expr, t: TyId) -> Value {
        let int = self.l.cx.common.int;
        let v = self.expr(inner);
        let vt = self.f.ty(v);
        let Ty::Adt(id, args) = self.l.cx.get(vt).clone() else { return v };
        let tag = self.emit(Inst::Tag(v), int);
        let is_ok = self.cmp_const(tag, Const::Int(0), int);
        let ok = self.new_block();
        let fail = self.new_block();
        self.term(Term::Branch(is_ok, ok, vec![], fail, vec![]));
        self.seal(ok);
        self.seal(fail);
        self.switch_to(fail);
        let ret_t = self.ret_ty;
        let out = if id == self.l.cx.opt {
            let opt = self.l.cx.opt;
            self.emit(Inst::Variant(opt, 1, vec![]), ret_t)
        } else {
            let e1 = args.get(1).copied().unwrap_or(int);
            let err = self.emit(Inst::VariantField(v, 1, 0), e1);
            let e2 = match self.l.cx.get(ret_t).clone() {
                Ty::Adt(_, a) if a.len() == 2 => a[1],
                _ => e1,
            };
            let conv = match self.l.tr.try_convs.get(&(e.span.lo, e.span.hi)) {
                Some(TryConv::Variant(adt, vi)) => self.emit(Inst::Variant(*adt, *vi, vec![err]), e2),
                Some(TryConv::From) => {
                    let impl_ = self.l.cx.impls.iter().position(|im| im.trait_.as_deref() == Some("From") && self.l.cx.head(im.target) == self.l.cx.head(e2) && im.trait_args.first() == Some(&e1));
                    match impl_ {
                        Some(i) => {
                            let mut map = HashMap::new();
                            match_ty(self.l.cx, self.l.cx.impls[i].target, e2, &mut map);
                            let fid = self.l.request(FnRef::Impl(i as u32, "from".into()), map);
                            self.emit(Inst::Call(fid, vec![err]), e2)
                        }
                        None => err,
                    }
                }
                _ => err,
            };
            let res = self.l.cx.res;
            self.emit(Inst::Variant(res, 1, vec![conv]), ret_t)
        };
        self.ret(out);
        self.switch_to(ok);
        self.emit(Inst::VariantField(v, 0, 0), t)
    }

    /// `comptime e`: a function of no arguments computing `e`, called here; the driver
    /// evaluates it before code generation and puts its value in place of the call.
    fn comptime(&mut self, body: &'a Expr, span: crate::source::Span, t: TyId) -> Value {
        self.l.closures += 1;
        let name = format!("{}.comptime{}", self.f.name, self.l.closures);
        let fid = self.l.reserve(name.clone());
        let func = Func::new(name, vec![], t, vec![]);
        let subst = self.subst.clone();
        let self_ty = self.self_ty;
        let mut fl = FnLower::new(self.l, func, subst, t);
        fl.self_ty = self_ty;
        fl.fn_name = "comptime".into();
        let v = fl.expr(body);
        fl.ret(v);
        let f = fl.finish();
        self.l.prog.funcs[fid.0 as usize] = f;
        self.l.prog.comptime.push((fid, span));
        self.emit(Inst::Call(fid, vec![]), t)
    }

    /// What `type_info` says of `t`: its name without generic arguments ("" for a tuple) and its kind.
    fn type_desc(&self, t: TyId) -> (String, &'static str) {
        let kind = match self.l.cx.get(t) {
            Ty::Int(_) => "int",
            Ty::Float(_) => "float",
            Ty::Bool => "bool",
            Ty::Char => "char",
            Ty::Str => "str",
            Ty::Unit => "unit",
            Ty::Builtin(Builtin::List, _) => "list",
            Ty::Tuple(_) => "tuple",
            Ty::Adt(id, _) => match self.l.cx.adt(*id).kind {
                AdtKind::Struct(_) => "struct",
                AdtKind::Enum(_) => "enum",
            },
            _ => "other",
        };
        let name = if kind == "tuple" { String::new() } else { type_name(&self.l.cx.show(t)).to_string() };
        (name, kind)
    }

    /// The `TypeInfo[t]` value.
    fn type_info_value(&mut self, t: TyId) -> Value {
        let (name, kind) = self.type_desc(t);
        let ti = self.l.cx.adt_by_name["TypeInfo"];
        let tt = self.l.cx.intern(Ty::Adt(ti, vec![t]));
        let s = self.l.cx.common.str;
        let n = self.emit(Inst::Const(Const::Str(name)), s);
        let k = self.emit(Inst::Const(Const::Str(kind.into())), s);
        self.emit(Inst::Struct(ti, vec![n, k]), tt)
    }

    /// The fields of `t` (a struct or tuple) with their types.
    fn fields_of(&mut self, t: TyId) -> Vec<(String, TyId)> {
        match self.l.cx.get(t).clone() {
            Ty::Tuple(ts) => ts.into_iter().enumerate().map(|(i, x)| (i.to_string(), x)).collect(),
            Ty::Adt(id, args) => {
                let def = self.l.cx.adt(id).clone();
                let map: HashMap<String, TyId> = def.generics.iter().cloned().zip(args).collect();
                match &def.kind {
                    AdtKind::Struct(fs) => fs.iter().map(|f| (f.name.clone(), self.l.cx.subst(f.ty, &map))).collect(),
                    AdtKind::Enum(_) => vec![],
                }
            }
            _ => vec![],
        }
    }

    /// The variants of `t` as (name, named, fields): an enum's, or the struct or tuple itself.
    fn variants_of(&mut self, t: TyId) -> Vec<(String, bool, Vec<(String, TyId)>)> {
        match self.l.cx.get(t).clone() {
            Ty::Adt(id, args) if matches!(self.l.cx.adt(id).kind, AdtKind::Enum(_)) => {
                let def = self.l.cx.adt(id).clone();
                let map: HashMap<String, TyId> = def.generics.iter().cloned().zip(args).collect();
                let AdtKind::Enum(vs) = &def.kind else { return vec![] };
                vs.iter()
                    .map(|v| {
                        let fs = v.fields.iter().enumerate().map(|(i, f)| (if v.named { f.name.clone() } else { i.to_string() }, self.l.cx.subst(f.ty, &map))).collect();
                        (v.name.clone(), v.named, fs)
                    })
                    .collect()
            }
            Ty::Adt(..) => {
                let (name, _) = self.type_desc(t);
                vec![(name, true, self.fields_of(t))]
            }
            Ty::Tuple(_) => vec![(String::new(), false, self.fields_of(t))],
            _ => vec![],
        }
    }

    /// The `index` of a `FieldInfo` or `VariantInfo` value built by a `comptime for`.
    fn info_index(&self, v: Value, e: &Expr) -> Option<u32> {
        if let Some(l) = self.local(e.span)
            && let Some(k) = self.reflect_index.get(&l)
        {
            return Some(*k);
        }
        let sir::ValueDef::Inst(Inst::Struct(_, ops)) = &self.f.values[v.0 as usize].def else { return None };
        match &self.f.values[ops.get(1)?.0 as usize].def {
            sir::ValueDef::Inst(Inst::Const(Const::Int(i))) => Some(*i as u32),
            _ => None,
        }
    }

    /// `comptime for x in base.fields { body }` (or `.variants`): the body once per field or variant of
    /// the type, with the field's type for the generic parameter `x@<offset>` the checker gave it. A
    /// body whose value has that type builds the value (the checker typed the loop as it).
    fn reflect_for(&mut self, pat: &'a Pat, base: &'a Expr, which: &str, body: &'a Block, t: TyId) -> Value {
        let bt = self.ty_of(base);
        let ids = |s: &Self, n: &str| s.l.cx.adt_by_name.get(n).copied();
        let (ti, fi, vi) = (ids(self, "TypeInfo"), ids(self, "FieldInfo"), ids(self, "VariantInfo"));
        let (Some(fi), Some(vi)) = (fi, vi) else { return self.unit() };
        // (owner, items: name, index, field type or variant fields)
        let (owner, items): (TyId, Vec<(String, bool, Vec<(String, TyId)>)>) = match self.l.cx.get(bt).clone() {
            Ty::Adt(i, a) if Some(i) == ti && which == "fields" => (a[0], self.fields_of(a[0]).into_iter().map(|(n, x)| (n, false, vec![(String::new(), x)])).collect()),
            Ty::Adt(i, a) if Some(i) == ti => (a[0], self.variants_of(a[0])),
            Ty::Adt(i, a) if i == vi => {
                // The fields of one variant: their names come from the variant.
                let bv = self.expr(base);
                let k = self.info_index(bv, base).unwrap_or(0) as usize;
                let vs = self.variants_of(a[0]);
                let fs = vs.get(k).map(|v| v.2.clone()).unwrap_or_default();
                (a[1], fs.into_iter().map(|(n, x)| (n, false, vec![(String::new(), x)])).collect())
            }
            _ => return self.unit(),
        };
        let pname = match &pat.kind {
            PatKind::Bind(id) => format!("{}@{}", id.name, pat.span.lo),
            _ => format!("_@{}", pat.span.lo),
        };
        let local = match &pat.kind {
            PatKind::Bind(id) => self.local(id.span),
            _ => None,
        };
        let builds = which == "fields" && !self.is_unit(t);
        let (int, bool_t, str_t) = (self.l.cx.common.int, self.l.cx.common.bool, self.l.cx.common.str);
        let mut parts = vec![];
        for (k, (name, named, fs)) in items.into_iter().enumerate() {
            let ft = if which == "fields" { fs[0].1 } else { self.l.cx.intern(Ty::Tuple(fs.iter().map(|f| f.1).collect())) };
            self.subst.insert(pname.clone(), ft);
            let n = self.emit(Inst::Const(Const::Str(name)), str_t);
            let i = self.emit(Inst::Const(Const::Int(k as i128)), int);
            let info = if which == "fields" {
                let ty = self.type_info_value(ft);
                let it = self.l.cx.intern(Ty::Adt(fi, vec![owner, ft]));
                self.emit(Inst::Struct(fi, vec![n, i, ty]), it)
            } else {
                let nm = self.emit(Inst::Const(Const::Bool(named)), bool_t);
                let c = self.emit(Inst::Const(Const::Int(fs.len() as i128)), int);
                let it = self.l.cx.intern(Ty::Adt(vi, vec![owner, ft]));
                self.emit(Inst::Struct(vi, vec![n, i, nm, c]), it)
            };
            let known: HashSet<Var> = self.var_ty.keys().copied().collect();
            if let Some(l) = local {
                self.var_ty.remove(&Var::Local(l));
                self.write(Var::Local(l), info);
                self.reflect_index.insert(l, k as u32);
            }
            let v = self.block(body);
            if builds {
                parts.push(v);
            }
            // Locals of the body have another type in the next iteration.
            self.var_ty.retain(|x, _| known.contains(x));
        }
        self.subst.remove(&pname);
        if let Some(l) = local {
            self.reflect_index.remove(&l);
        }
        if !builds {
            return self.unit();
        }
        match self.l.cx.get(owner).clone() {
            Ty::Adt(id, _) => self.emit(Inst::Struct(id, parts), owner),
            _ => self.emit(Inst::Tuple(parts), owner),
        }
    }

    /// `FieldInfo.get`, `VariantInfo.get`, `VariantInfo.make` and `Str.of_item`.
    fn reflect_intrinsic(&mut self, bname: &str, recv: &Expr, vals: &[Value], t: TyId) -> Option<Value> {
        if bname == "Str.of_item" {
            let at = self.f.ty(vals[0]);
            return Some(self.show_item(vals[0], at, t));
        }
        if !matches!(bname, "FieldInfo.get" | "VariantInfo.get" | "VariantInfo.make") {
            return None;
        }
        let owner = match self.l.cx.get(self.f.ty(vals[0])) {
            Ty::Adt(_, a) => a[0],
            _ => return None,
        };
        let Some(k) = self.info_index(vals[0], recv) else {
            self.term(Term::Trap("reflection info used outside its `comptime for`".into(), self.f.pos));
            return Some(self.emit(Inst::Const(Const::Unit), t));
        };
        let x = vals[1];
        let enum_id = match self.l.cx.get(owner) {
            Ty::Adt(id, _) if matches!(self.l.cx.adt(*id).kind, AdtKind::Enum(_)) => Some(*id),
            _ => None,
        };
        let tuple = matches!(self.l.cx.get(owner), Ty::Tuple(_));
        let v = match bname {
            "FieldInfo.get" if tuple => self.emit(Inst::TupleGet(x, k), t),
            "FieldInfo.get" => self.emit(Inst::Field(x, k), t),
            "VariantInfo.make" => {
                let fs = self.variants_of(owner).get(k as usize).map(|v| v.2.clone()).unwrap_or_default();
                let parts: Vec<Value> = fs.iter().enumerate().map(|(j, f)| self.emit(Inst::TupleGet(x, j as u32), f.1)).collect();
                match (enum_id, self.l.cx.get(owner).clone()) {
                    (Some(id), _) => self.emit(Inst::Variant(id, k, parts), t),
                    (None, Ty::Adt(id, _)) => self.emit(Inst::Struct(id, parts), t),
                    _ => x,
                }
            }
            _ => {
                // `VariantInfo.get`: `some` of the fields when `x` is variant `k`.
                let opt = self.l.cx.opt;
                let ft = match self.l.cx.get(t) {
                    Ty::Adt(_, a) => a[0],
                    _ => t,
                };
                let fs = self.variants_of(owner).get(k as usize).map(|v| v.2.clone()).unwrap_or_default();
                let Some(id) = enum_id else {
                    let tup = if tuple { x } else {
                        let parts: Vec<Value> = fs.iter().enumerate().map(|(j, f)| self.emit(Inst::Field(x, j as u32), f.1)).collect();
                        self.emit(Inst::Tuple(parts), ft)
                    };
                    return Some(self.emit(Inst::Variant(opt, 0, vec![tup]), t));
                };
                let _ = id;
                let int = self.l.cx.common.int;
                let bool_t = self.l.cx.common.bool;
                let tag = self.emit(Inst::Tag(x), int);
                let kv = self.emit(Inst::Const(Const::Int(k as i128)), int);
                let c = self.emit(Inst::Bin(sir::BinOp::Eq, tag, kv), bool_t);
                let (yes, no, join) = (self.new_block(), self.new_block(), self.new_block());
                let p = self.f.add_param(join, t);
                self.term(Term::Branch(c, yes, vec![], no, vec![]));
                self.seal(yes);
                self.seal(no);
                self.switch_to(yes);
                let parts: Vec<Value> = fs.iter().enumerate().map(|(j, f)| self.emit(Inst::VariantField(x, k, j as u32), f.1)).collect();
                let tup = self.emit(Inst::Tuple(parts), ft);
                let s = self.emit(Inst::Variant(opt, 0, vec![tup]), t);
                self.jump(join, vec![s]);
                self.switch_to(no);
                let n = self.emit(Inst::Variant(opt, 1, vec![]), t);
                self.jump(join, vec![n]);
                self.seal(join);
                self.switch_to(join);
                p
            }
        };
        Some(v)
    }

    /// `show` of a value inside another one: text and characters in quotes.
    fn show_item(&mut self, v: Value, vt: TyId, str_ty: TyId) -> Value {
        if matches!(self.l.cx.get(vt), Ty::Str | Ty::Char) {
            return self.call_inherent(vt, "quoted", vec![v], str_ty);
        }
        self.show(v, vt, str_ty)
    }

    /// The library's generic `Str` function `name` (`of_items`, `of_struct`, ...) for `T = targ`.
    fn call_str_fn(&mut self, name: &str, targ: TyId, v: Value, t: TyId) -> Value {
        let str_t = self.l.cx.common.str;
        let (i, mut map) = self.l.find_inherent(str_t, name).unwrap_or_else(|| panic!("std function Str.{name} missing"));
        map.insert("T".into(), targ);
        let fid = self.l.request(FnRef::Impl(i as u32, name.into()), map);
        self.emit(Inst::Call(fid, vec![v]), t)
    }

    /// `json.to_value` and `json.from_at` for the type at hand: a call of the library function
    /// for its kind (`json.struct_to`, `json.list_from`, ...); numbers go through `Float`.
    fn json_call(&mut self, name: &str, mut vals: Vec<Value>, t: TyId) -> Value {
        let to = name == "json.to_value";
        let at = if to {
            self.f.ty(vals[0])
        } else {
            match self.l.cx.get(t) {
                Ty::Adt(_, a) => a[0],
                _ => t,
            }
        };
        let (kind, targ) = match self.l.cx.get(at).clone() {
            Ty::Int(_) if !to => ("int", at),
            Ty::Float(_) if !to => ("float", at),
            Ty::Int(_) | Ty::Float(_) => {
                let float = self.l.cx.common.float;
                if at != float {
                    let n = type_name(&self.l.cx.show(at)).to_string();
                    vals[0] = self.emit(Inst::Builtin(format!("{n}.to"), vec![vals[0]]), float);
                }
                ("number", at)
            }
            Ty::Bool => ("bool", at),
            Ty::Char => ("char", at),
            Ty::Str => ("text", at),
            Ty::Unit => ("unit", at),
            Ty::Builtin(Builtin::List, a) => ("list", a[0]),
            Ty::Adt(id, a) if id == self.l.cx.opt => ("opt", a[0]),
            Ty::Tuple(_) => ("tuple", at),
            Ty::Adt(id, _) if matches!(self.l.cx.adt(id).kind, AdtKind::Enum(_)) => ("enum", at),
            Ty::Adt(..) => ("struct", at),
            _ => ("", at),
        };
        let fname = format!("json.{kind}_{}", if to { "to" } else { "from" });
        let item = self.l.module.items.iter().position(|i| matches!(&i.kind, ItemKind::Fn(f) if f.name.name == fname));
        let Some(item) = item else {
            let shown = self.l.cx.show(at);
            self.term(Term::Trap(format!("`{shown}` has no JSON form"), self.f.pos));
            return self.emit(Inst::Const(Const::Unit), t);
        };
        let mut map = HashMap::new();
        if let ItemKind::Fn(f) = &self.l.module.items[item].kind
            && !f.generics.is_empty()
        {
            map.insert("T".to_string(), targ);
        }
        let fid = self.l.request(FnRef::Item(item as u32), map);
        self.emit(Inst::Call(fid, vals), t)
    }

    fn closure(&mut self, e: &'a Expr, params: &'a [ClosureParam], body: &'a Expr, t: TyId) -> Value {
        // Captures: locals used in the body but declared outside it.
        let mut declared = vec![];
        for p in params {
            if let Some(l) = self.local(p.name.span) {
                declared.push(l);
            }
        }
        collect_declared(body, self.l.res, &mut declared);
        let mut used = vec![];
        collect_locals(body, self.l.res, &mut used);
        let mut captures: Vec<u32> = used.into_iter().filter(|l| !declared.contains(l)).collect();
        captures.sort();
        captures.dedup();
        let uses_self = mentions_self(body);
        let Ty::Fn { params: ptys, ret, .. } = self.l.cx.get(t).clone() else { return self.unit() };
        let mut cap_vals = vec![];
        let mut cap_tys = vec![];
        for &l in &captures {
            let lt = self.local_ty(l);
            self.var_ty.entry(Var::Local(l)).or_insert(lt);
            let v = self.read(Var::Local(l));
            cap_tys.push(self.f.ty(v));
            cap_vals.push(v);
        }
        if uses_self {
            let v = self.read(Var::SelfV);
            cap_tys.push(self.f.ty(v));
            cap_vals.push(v);
        }
        self.l.closures += 1;
        let name = format!("{}.closure{}", self.f.name, self.l.closures);
        let fid = self.l.reserve(name.clone());
        let mut all = cap_tys.clone();
        all.extend(ptys.iter().copied());
        let mut func = Func::new(name, all, ret, vec![]);
        // Closures borrow their captures (owned by the closure object) and their arguments.
        func.borrowed = vec![true; func.params.len()];
        let subst = self.subst.clone();
        let self_ty = self.self_ty;
        let mut fl = FnLower::new(self.l, func, subst, ret);
        fl.self_ty = self_ty;
        fl.fn_name = "closure".into();
        let entry = fl.f.blocks[0].params.clone();
        let mut k = 0;
        for &l in &captures {
            fl.write(Var::Local(l), entry[k]);
            k += 1;
        }
        if uses_self {
            fl.write(Var::SelfV, entry[k]);
            k += 1;
        }
        for p in params {
            if let Some(l) = fl.local(p.name.span) {
                fl.write(Var::Local(l), entry[k]);
            }
            k += 1;
        }
        let v = fl.expr(body);
        fl.ret(v);
        let f = fl.finish();
        self.l.prog.funcs[fid.0 as usize] = f;
        let _ = e;
        self.emit(Inst::Closure(fid, cap_vals), t)
    }

    // ------------------------------------------------------------ calls

    fn args(&mut self, args: &'a [Arg]) -> (Vec<Value>, Vec<&'a Expr>) {
        let mut vals = vec![];
        let mut wb = vec![];
        for a in args {
            vals.push(self.expr(&a.expr));
            if a.mode == ParamMode::Mut {
                wb.push(&a.expr);
            }
        }
        (vals, wb)
    }

    /// Emit a call returning `ret`; with write-backs the callee returns `(ret, muts...)`.
    fn finish_call(&mut self, inst_of: impl FnOnce(Vec<Value>) -> Inst, vals: Vec<Value>, wb: Vec<&'a Expr>, ret: TyId) -> Value {
        if wb.is_empty() {
            return self.emit(inst_of(vals), ret);
        }
        let mut tys = vec![ret];
        for p in &wb {
            tys.push(self.ty_of(p));
        }
        let tt = self.l.cx.intern(Ty::Tuple(tys.clone()));
        let r = self.emit(inst_of(vals), tt);
        let out = self.emit(Inst::TupleGet(r, 0), ret);
        for (k, p) in wb.into_iter().enumerate() {
            let nv = self.emit(Inst::TupleGet(r, k as u32 + 1), tys[k + 1]);
            self.assign(p, nv);
        }
        out
    }

    fn call(&mut self, _e: &'a Expr, callee: &'a Expr, args: &'a [Arg], t: TyId) -> Value {
        // Direct calls to named functions (possibly with explicit type arguments).
        let named = match &callee.kind {
            ExprKind::Ident(n) => Some((n.as_str(), callee)),
            ExprKind::Index { base, .. } => match &base.kind {
                ExprKind::Ident(n) => Some((n.as_str(), base.as_ref())),
                _ => None,
            },
            _ => None,
        };
        if let Some((n, id)) = named {
            match self.l.res.uses.get(&id.span.lo).copied() {
                Some(Def::Item(i)) => match &self.l.module.items[i as usize].kind {
                    ItemKind::Fn(_) => {
                        let ft = self.ty_of(callee);
                        let fid = self.item_instance(i, callee, ft);
                        let (vals, wb) = self.args(args);
                        return self.finish_call(|v| Inst::Call(fid, v), vals, wb, t);
                    }
                    ItemKind::Extern(_) => {
                        let (vals, _) = self.args(args);
                        return self.emit(Inst::CallExtern(n.to_string(), vals), t);
                    }
                    _ => {}
                },
                Some(Def::Builtin) => return self.builtin_call(n, args, t),
                _ => {}
            }
        }
        // A library function with explicit generic arguments: `json.decode[User](text)`.
        if let ExprKind::Index { base: field, .. } = &callee.kind
            && let ExprKind::Field { base: m, name } = &field.kind
            && matches!(m.kind, ExprKind::Ident(_))
            && matches!(self.l.res.uses.get(&m.span.lo), Some(Def::Import(_)))
            && let Some(Def::Item(i)) = self.l.res.uses.get(&name.span.lo).copied()
            && let ItemKind::Fn(d) = &self.l.module.items[i as usize].kind
        {
            if self.l.module.items[i as usize].has_attr("intrinsic") {
                let (vals, _) = self.args(args);
                return self.intrinsic_fn(&d.name.name, vals, t);
            }
            let ft = self.ty_of(callee);
            let fid = self.item_instance(i, callee, ft);
            let (vals, wb) = self.args(args);
            return self.finish_call(|v| Inst::Call(fid, v), vals, wb, t);
        }
        // A method with explicit generic arguments: `x.to[F64]()`.
        if let ExprKind::Index { base: field, .. } = &callee.kind
            && let ExprKind::Field { base, .. } = &field.kind
            && let Some(target) = self.l.tr.method_targets.get(&(field.span.lo, field.span.hi)).cloned()
        {
            return self.method_call(field, base, target.origin, &target.name, args, t);
        }
        if let ExprKind::Field { base, name } = &callee.kind {
            // Function of an imported standard-library module.
            if let ExprKind::Ident(_) = &base.kind
                && matches!(self.l.res.uses.get(&base.span.lo), Some(Def::Import(_)))
                && let Some(Def::Item(i)) = self.l.res.uses.get(&name.span.lo).copied()
            {
                let item = &self.l.module.items[i as usize];
                if let ItemKind::Fn(d) = &item.kind {
                    if item.has_attr("intrinsic") {
                        let (vals, _) = self.args(args);
                        return self.intrinsic_fn(&d.name.name, vals, t);
                    }
                    let ft = self.ty_of(callee);
                    let fid = self.item_instance(i, callee, ft);
                    let (vals, wb) = self.args(args);
                    return self.finish_call(|v| Inst::Call(fid, v), vals, wb, t);
                }
            }
            // Method or associated function resolved by the type checker.
            if let Some(target) = self.l.tr.method_targets.get(&(callee.span.lo, callee.span.hi)).cloned() {
                return self.method_call(callee, base, target.origin, &target.name, args, t);
            }
            // Enum variant constructor.
            if self.names_item(base)
                && let Some((id, vi, _)) = self.variant_of(t, &name.name)
            {
                let (vals, _) = self.args(args);
                return self.emit(Inst::Variant(id, vi, vals), t);
            }
            // Library call (module function or method of a built-in type).
            let bt = self.ty_of(base);
            let is_module = matches!(&base.kind, ExprKind::Ident(_)) && matches!(self.l.res.uses.get(&base.span.lo), Some(Def::Import(_)));
            if is_module {
                let ExprKind::Ident(m) = &base.kind else { unreachable!() };
                let (vals, _) = self.args(args);
                return self.emit(Inst::Builtin(format!("{m}.{}", name.name), vals), t);
            }
            let recv = self.expr(base);
            let (mut vals, _) = self.args(args);
            vals.insert(0, recv);
            let head = type_name(&self.l.cx.show(bt)).to_string();
            let bname = format!("{head}.{}", name.name);
            if MUTATING_BUILTINS.contains(&name.name.as_str()) && !matches!(self.l.cx.get(bt), Ty::Fn { .. }) {
                let tt = self.l.cx.intern(Ty::Tuple(vec![t, bt]));
                let r = self.emit(Inst::Builtin(bname, vals), tt);
                let out = self.emit(Inst::TupleGet(r, 0), t);
                let nr = self.emit(Inst::TupleGet(r, 1), bt);
                self.assign(base, nr);
                return out;
            }
            if let Ty::Fn { .. } = self.l.cx.get(bt) {
                // A struct field holding a function.
                let f = vals.remove(0);
                return self.emit(Inst::CallIndirect(f, vals), t);
            }
            return self.emit(Inst::Builtin(bname, vals), t);
        }
        let f = self.expr(callee);
        let (vals, _) = self.args(args);
        self.emit(Inst::CallIndirect(f, vals), t)
    }

    /// A call of a library function the compiler implements.
    fn intrinsic_fn(&mut self, name: &str, vals: Vec<Value>, t: TyId) -> Value {
        if name == "json.to_value" || name == "json.from_at" {
            return self.json_call(name, vals, t);
        }
        self.emit(Inst::Builtin(name.to_string(), vals), t)
    }

    fn builtin_call(&mut self, n: &str, args: &'a [Arg], t: TyId) -> Value {
        let (vals, _) = self.args(args);
        match n {
            "some" | "ok" => {
                let adt = if n == "some" { self.l.cx.opt } else { self.l.cx.res };
                self.emit(Inst::Variant(adt, 0, vals), t)
            }
            "err" => {
                let res = self.l.cx.res;
                self.emit(Inst::Variant(res, 1, vals), t)
            }
            "panic" => {
                self.emit(Inst::Builtin("panic".into(), vals), t);
                self.term(Term::Trap("panic".into(), self.f.pos));
                self.unit()
            }
            "todo" => {
                self.term(Term::Trap("not yet implemented".into(), self.f.pos));
                self.unit()
            }
            "unreachable" => {
                self.term(Term::Trap("entered unreachable code".into(), self.f.pos));
                self.unit()
            }
            "asm" => {
                // The interpolated values are the operands, `{0}`, `{1}`, ... in the text.
                let (mut text, mut ops) = (String::new(), vec![]);
                if let Some(ExprKind::Str(parts)) = args.first().map(|a| &a.expr.kind) {
                    for p in parts {
                        match p {
                            StrPart::Lit(s) => text.push_str(s),
                            StrPart::Expr(x) => {
                                text.push_str(&format!("{{{}}}", ops.len()));
                                ops.push(self.expr(x));
                            }
                        }
                    }
                }
                self.emit(Inst::Asm(text, ops), t)
            }
            _ => self.emit(Inst::Builtin(n.to_string(), vals), t),
        }
    }

    fn method_call(&mut self, callee: &'a Expr, base: &'a Expr, origin: MethodOrigin, name: &str, args: &'a [Arg], t: TyId) -> Value {
        let self_mode = self.l.tr.self_modes.get(&(callee.span.lo, callee.span.hi)).copied();
        let fn_ty = self.ty_of(callee);
        // Self type: the receiver, or the type named in `Type.f` / `T.f`.
        let self_ty = if self_mode.is_some() {
            self.ty_of(base)
        } else {
            match &base.kind {
                ExprKind::Ident(g) if matches!(self.l.res.uses.get(&base.span.lo), Some(Def::Generic)) => {
                    let p = self.l.cx.intern(Ty::Param(g.clone()));
                    self.ty(p)
                }
                ExprKind::SelfType => self.self_ty.unwrap_or(t),
                _ => {
                    // `Point.new(...)`: deduce the impl's generics from the call.
                    t
                }
            }
        };
        // Methods the compiler implements (library intrinsics).
        if let MethodOrigin::Impl(i) = &origin
            && self.l.impl_intrinsic(*i, name)
        {
            let target = self.l.cx.impls[*i].target;
            let bname = format!("{}.{name}", type_name(&self.l.cx.show(target)));
            let mut vals = vec![];
            if self_mode.is_some() {
                vals.push(self.expr(base));
            }
            let (avals, _) = self.args(args);
            vals.extend(avals);
            if bname == "Int.hash_of" {
                let at = self.ty_of(&args[0].expr);
                return self.hash_value(vals[0], at);
            }
            if let Some(v) = self.reflect_intrinsic(&bname, base, &vals, t) {
                return v;
            }
            if bname == "Int.flat_key" {
                let at = self.ty_of(&args[0].expr);
                let flat = matches!(self.l.cx.get(at), Ty::Int(_) | Ty::Float(_) | Ty::Bool | Ty::Char | Ty::Str | Ty::Unit);
                let bool_t = self.l.cx.common.bool;
                return self.emit(Inst::Const(Const::Bool(flat)), bool_t);
            }
            if self_mode == Some(ParamMode::Mut) {
                // Returns `(result, updated receiver)`; the receiver is written back.
                let bt = self.ty_of(base);
                if bname == "List.push" || bname == "List.set" {
                    // These return the updated list itself.
                    let r = self.emit(Inst::Builtin(bname, vals), bt);
                    self.assign(base, r);
                    return self.unit();
                }
                let tt = self.l.cx.intern(Ty::Tuple(vec![t, bt]));
                let r = self.emit(Inst::Builtin(bname, vals), tt);
                let out = self.emit(Inst::TupleGet(r, 0), t);
                let nr = self.emit(Inst::TupleGet(r, 1), bt);
                self.assign(base, nr);
                return out;
            }
            return self.emit(Inst::Builtin(bname, vals), t);
        }
        let fid = match origin {
            MethodOrigin::Impl(i) => {
                let im = self.l.cx.impls[i].clone();
                let sig = im.methods.iter().find(|m| m.name == name).cloned();
                let mut map = HashMap::new();
                if self_mode.is_some() || !matches!(base.kind, ExprKind::Ident(_)) {
                    match_ty(self.l.cx, im.target, self_ty, &mut map);
                }
                if let (Some(sig), Ty::Fn { params, ret, .. }) = (&sig, self.l.cx.get(fn_ty).clone()) {
                    for (p, c) in sig.params.iter().zip(params) {
                        match_ty(self.l.cx, p.ty, c, &mut map);
                    }
                    match_ty(self.l.cx, sig.ret, ret, &mut map);
                }
                if self_mode.is_none() {
                    // Associated function: target generics may only appear in the result.
                    let target = self.l.cx.subst(im.target, &map);
                    map.insert("Self".into(), target);
                }
                map.remove("Self");
                // `List[Int].sort` runs the radix sort of the library instead of the generic merge sort.
                let special = if name == "sort" && self.l.module.items[im.item as usize].from_std() { self.int_list_special(self_ty, "sort_ints") } else { None };
                match special {
                    Some((j, m)) => Some(self.l.request(FnRef::Impl(j as u32, "sort_ints".into()), m)),
                    None => Some(self.l.request(FnRef::Impl(i as u32, name.to_string()), map)),
                }
            }
            MethodOrigin::Trait(tr) => {
                if let Some((i, map)) = self.l.find_impl(self_ty, &tr, name) {
                    Some(self.l.request(FnRef::Impl(i as u32, name.to_string()), map))
                } else if let Some(owner) = self.l.default_body(self_ty, &tr, name) {
                    let mut map = HashMap::new();
                    map.insert("Self".to_string(), self_ty);
                    Some(self.l.request(FnRef::TraitDefault(owner, name.to_string()), map))
                } else {
                    None
                }
            }
        };
        let mut vals = vec![];
        let mut wb = vec![];
        if self_mode.is_some() {
            vals.push(self.expr(base));
            if self_mode == Some(ParamMode::Mut) {
                wb.push(base);
            }
        }
        let (avals, awb) = self.args(args);
        vals.extend(avals);
        wb.extend(awb);
        match fid {
            Some(fid) => self.finish_call(|v| Inst::Call(fid, v), vals, wb, t),
            None => {
                // Derived or built-in trait method (`x.show()` on `Int`, derived `eq`, ...).
                let tname = match self.l.tr.method_targets.get(&(callee.span.lo, callee.span.hi)).map(|m| &m.origin) {
                    Some(MethodOrigin::Trait(tr)) => tr.clone(),
                    _ => String::new(),
                };
                match (tname.as_str(), name) {
                    ("Show", "show") => {
                        let vt = self.f.ty(vals[0]);
                        self.show(vals[0], vt, t)
                    }
                    // Values are copied on write: a clone is the value.
                    ("Clone", "clone") => vals[0],
                    _ => self.emit(Inst::Builtin(format!("{tname}.{name}"), vals), t),
                }
            }
        }
    }

    /// Whether `e` names an item: `Shape`, or `fs.Err` from a library module.
    fn names_item(&self, e: &Expr) -> bool {
        let at = match &e.kind {
            ExprKind::Ident(_) => e.span.lo,
            ExprKind::Field { base, name } if matches!(base.kind, ExprKind::Ident(_)) && matches!(self.l.res.uses.get(&base.span.lo), Some(Def::Import(_))) => name.span.lo,
            _ => return false,
        };
        match self.l.res.uses.get(&at) {
            Some(Def::Item(_)) => true,
            // A type of the prelude (`Order`) is no item of the module.
            Some(Def::Builtin) => matches!(&e.kind, ExprKind::Ident(n) if self.l.cx.adt_by_name.contains_key(n)),
            _ => false,
        }
    }

    fn field(&mut self, base: &'a Expr, name: &'a Ident, t: TyId) -> Value {
        // Constant of an imported standard-library module.
        if let ExprKind::Ident(_) = &base.kind
            && matches!(self.l.res.uses.get(&base.span.lo), Some(Def::Import(_)))
            && let Some(Def::Item(i)) = self.l.res.uses.get(&name.span.lo).copied()
            && let ItemKind::Const(c) = &self.l.module.items[i as usize].kind
            && let Some(fid) = self.l.const_fn(&c.name.name)
        {
            return self.emit(Inst::Call(fid, vec![]), t);
        }
        // `Enum.Unit` variant.
        if self.names_item(base)
            && let Some((id, vi, fields)) = self.variant_of(t, &name.name)
            && fields.is_empty()
        {
            return self.emit(Inst::Variant(id, vi, vec![]), t);
        }
        if let ExprKind::Ident(m) = &base.kind
            && matches!(self.l.res.uses.get(&base.span.lo), Some(Def::Import(_)))
        {
            return self.emit(Inst::Builtin(format!("value:{m}.{}", name.name), vec![]), t);
        }
        let bv = self.expr(base);
        let bt = self.f.ty(bv);
        if let Ty::Adt(id, _) = self.l.cx.get(bt)
            && let AdtKind::Struct(fs) = &self.l.cx.adt(*id).kind
            && let Some(i) = fs.iter().position(|f| f.name == name.name)
        {
            return self.emit(Inst::Field(bv, i as u32), t);
        }
        self.emit(Inst::Builtin(format!("field:{}", name.name), vec![bv]), t)
    }
}

fn collect_locals(e: &Expr, res: &Resolution, out: &mut Vec<u32>) {
    walk(e, &mut |x| {
        if let ExprKind::Ident(_) = &x.kind
            && let Some(Def::Local(l)) = res.uses.get(&x.span.lo)
        {
            out.push(*l);
        }
        if let ExprKind::StructLit { fields, .. } = &x.kind {
            for f in fields {
                if f.value.is_none()
                    && let Some(Def::Local(l)) = res.uses.get(&f.name.span.lo)
                {
                    out.push(*l);
                }
            }
        }
    });
}

fn mentions_self(e: &Expr) -> bool {
    let mut found = false;
    walk(e, &mut |x| {
        if matches!(x.kind, ExprKind::SelfValue) {
            found = true;
        }
    });
    found
}

/// Locals bound anywhere inside `e` (let/var/patterns/closure parameters).
fn collect_declared(e: &Expr, res: &Resolution, out: &mut Vec<u32>) {
    fn add(sp: crate::source::Span, res: &Resolution, out: &mut Vec<u32>) {
        if let Some(Def::Local(l)) = res.uses.get(&sp.lo) {
            out.push(*l);
        }
    }
    fn pat(p: &Pat, res: &Resolution, out: &mut Vec<u32>) {
        match &p.kind {
            PatKind::Bind(id) => add(id.span, res, out),
            PatKind::Tuple(ps) | PatKind::Variant { args: ps, .. } | PatKind::Or(ps) => ps.iter().for_each(|p| pat(p, res, out)),
            PatKind::Struct { fields, .. } => {
                for (n, sub) in fields {
                    match sub {
                        Some(p) => pat(p, res, out),
                        None => add(n.span, res, out),
                    }
                }
            }
            _ => {}
        }
    }
    let mut pats: Vec<Pat> = vec![];
    let mut names: Vec<crate::source::Span> = vec![];
    walk(e, &mut |x| match &x.kind {
        ExprKind::Block(b) | ExprKind::Loop(b) | ExprKind::Unsafe(b) | ExprKind::While { body: b, .. } | ExprKind::With { body: b, .. } | ExprKind::If { then: b, .. } => {
            for s in &b.stmts {
                match &s.kind {
                    StmtKind::Let { pat, .. } => pats.push(pat.clone()),
                    StmtKind::Var { name, .. } => names.push(name.span),
                    _ => {}
                }
            }
        }
        ExprKind::For { pat, body, .. } => {
            pats.push(pat.clone());
            for s in &body.stmts {
                match &s.kind {
                    StmtKind::Let { pat, .. } => pats.push(pat.clone()),
                    StmtKind::Var { name, .. } => names.push(name.span),
                    _ => {}
                }
            }
        }
        ExprKind::Match { arms, .. } => arms.iter().for_each(|a| pats.push(a.pat.clone())),
        ExprKind::Closure { params, .. } => params.iter().for_each(|p| names.push(p.name.span)),
        _ => {}
    });
    for p in &pats {
        pat(p, res, out);
    }
    for sp in names {
        if let Some(Def::Local(l)) = res.uses.get(&sp.lo) {
            out.push(*l);
        }
    }
}

/// Pre-order walk over every expression nested in `e`.
fn walk(e: &Expr, f: &mut dyn FnMut(&Expr)) {
    f(e);
    let block = |b: &Block, f: &mut dyn FnMut(&Expr)| {
        for s in &b.stmts {
            match &s.kind {
                StmtKind::Let { init, .. } | StmtKind::Var { init, .. } => walk(init, f),
                StmtKind::Assign { place, value, .. } => {
                    walk(place, f);
                    walk(value, f);
                }
                StmtKind::Defer(x) | StmtKind::Expr(x) => walk(x, f),
                StmtKind::Assert { cond, msg } => {
                    walk(cond, f);
                    if let Some(m) = msg {
                        walk(m, f);
                    }
                }
            }
        }
    };
    match &e.kind {
        ExprKind::Str(parts) => parts.iter().for_each(|p| {
            if let StrPart::Expr(x) = p {
                walk(x, f)
            }
        }),
        ExprKind::Tuple(es) | ExprKind::List(es) => es.iter().for_each(|x| walk(x, f)),
        ExprKind::StructLit { ty, fields } => {
            walk(ty, f);
            fields.iter().filter_map(|x| x.value.as_ref()).for_each(|x| walk(x, f));
        }
        ExprKind::Unary { expr, .. } | ExprKind::Try(expr) | ExprKind::Comptime(expr) => walk(expr, f),
        ExprKind::Field { base, .. } | ExprKind::TupleField { base, .. } => walk(base, f),
        ExprKind::Binary { lhs, rhs, .. } => {
            walk(lhs, f);
            walk(rhs, f);
        }
        ExprKind::Range { lo, hi, .. } => lo.iter().chain(hi.iter()).for_each(|x| walk(x, f)),
        ExprKind::Call { callee, args } => {
            walk(callee, f);
            args.iter().for_each(|a| walk(&a.expr, f));
        }
        ExprKind::Index { base, args } => {
            walk(base, f);
            args.iter().for_each(|a| walk(a, f));
        }
        ExprKind::If { cond, then, else_ } => {
            walk(cond, f);
            block(then, f);
            if let Some(x) = else_ {
                walk(x, f);
            }
        }
        ExprKind::Match { scrutinee, arms } => {
            walk(scrutinee, f);
            for a in arms {
                if let Some(g) = &a.guard {
                    walk(g, f);
                }
                walk(&a.body, f);
            }
        }
        ExprKind::For { iter, body, .. } => {
            walk(iter, f);
            block(body, f);
        }
        ExprKind::While { cond, body } => {
            walk(cond, f);
            block(body, f);
        }
        ExprKind::Loop(b) | ExprKind::Block(b) | ExprKind::Unsafe(b) => block(b, f),
        ExprKind::With { value, body, .. } => {
            walk(value, f);
            block(body, f);
        }
        ExprKind::Closure { body, .. } => walk(body, f),
        ExprKind::Return(v) | ExprKind::Break(v) => {
            if let Some(v) = v {
                walk(v, f);
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::source::SourceFile;

    fn lower_src(src: &str) -> (Program, TyCtx) {
        let f = SourceFile::new("t.sq", src);
        let mut d = vec![];
        let c = crate::driver::check(&f, &mut d).expect("parses");
        assert!(!crate::diag::has_errors(&d), "{}", crate::diag::render_human(&d, &f));
        let crate::driver::Checked { module: m, res: r, mut cx, tr, .. } = c;
        let p = lower(&m, &r, &mut cx, &tr, Options::default());
        let errs = p.verify();
        assert!(errs.is_empty(), "{}\n{}", errs.join("\n"), p.print(&cx));
        (p, cx)
    }

    fn text(src: &str) -> String {
        let (p, cx) = lower_src(src);
        p.print(&cx)
    }

    #[test]
    fn arithmetic_and_ssa_loops() {
        let t = text("fn sum(n: Int) -> Int {\n    var s = 0\n    var i = 0\n    while i < n {\n        s += i\n        i += 1\n    }\n    s\n}\n");
        assert!(t.contains("lt"), "{t}");
        // Loop-carried variables become block parameters of the loop header.
        assert!(t.lines().any(|l| l.starts_with("b1(") && l.matches("Int").count() >= 2), "{t}");
    }

    #[test]
    fn if_and_match_join_values() {
        text("enum S { A, B(Int), C { x: Int } }\nfn f(s: S, c: Bool) -> Int {\n    let k = if c { 1 } else { 2 }\n    match s {\n        A => k\n        B(v) if v > 0 => v\n        B(_) => 0\n        C { x } => x\n    }\n}\n");
    }

    #[test]
    fn generics_are_instantiated() {
        let t = text("fn id[T](x: T) -> T {\n    x\n}\nfn f() -> Str {\n    let a = id(1)\n    id(\"s\")\n}\n");
        assert!(t.contains("fn id[Int]") && t.contains("fn id[Str]"), "{t}");
    }

    #[test]
    fn mut_params_copy_in_copy_out() {
        let t = text("fn bump(mut x: Int) {\n    x += 1\n}\nfn f() -> Int {\n    var a = 1\n    bump(mut a)\n    a\n}\n");
        assert!(t.contains("tuple_get"), "{t}");
    }

    #[test]
    fn methods_traits_and_closures() {
        text("struct P { x: Int }\nimpl P {\n    fn new(x: Int) -> P {\n        P { x }\n    }\n    fn get(self) -> Int {\n        self.x\n    }\n    fn inc(mut self) {\n        self.x += 1\n    }\n}\ntrait Twice {\n    fn one(self) -> Int\n    fn two(self) -> Int {\n        self.one() * 2\n    }\n}\nimpl Twice for P {\n    fn one(self) -> Int {\n        self.x\n    }\n}\nfn apply(g: |Int| -> Int, v: Int) -> Int {\n    g(v)\n}\nfn f() -> Int {\n    var p = P.new(1)\n    p.inc()\n    let k = 10\n    apply(|v| v + k, p.get() + p.two())\n}\n");
    }

    #[test]
    fn try_and_contracts() {
        let t = text("enum E { Io(Str) }\nfn read() -> Res[Int, Str] {\n    ok(1)\n}\nfn f(n: Int) -> Res[Int, E]\n    requires n > 0\n    ensures |r| true\n{\n    let v = read()?\n    ok(v + n)\n}\n");
        assert!(t.contains("requires #1"), "{t}");
        assert!(t.contains("variant E.0"), "{t}");
    }

    #[test]
    fn for_loops_and_defer() {
        text("fn note() {\n}\nfn f(xs: List[Int]) -> Int {\n    var s = 0\n    defer note()\n    for x in xs {\n        if x < 0 {\n            continue\n        }\n        s += x\n    }\n    for i in 0..=3 {\n        s += i\n    }\n    s\n}\n");
    }

    #[test]
    fn loop_with_break_value() {
        text("fn f() -> Int {\n    var i = 0\n    loop {\n        i += 1\n        if i > 5 {\n            break i * 2\n        }\n    }\n}\n");
    }

    #[test]
    fn examples_lower_and_verify() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples");
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_none_or(|e| e != "sq") || path.file_stem().unwrap() == "errors" {
                continue;
            }
            lower_src(&std::fs::read_to_string(&path).unwrap());
        }
    }
}
