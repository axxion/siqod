//! `comptime`: running Siqod at compile time.
//!
//! Lowering turns each `comptime e` into a function of no arguments and a call to it.
//! Before code generation this pass runs every such function on the interpreter, with a
//! step budget and without effects, and puts the value in place of the call: the compiled
//! program contains the constant, not the computation. Values must be numbers, booleans,
//! characters or text.

use std::collections::HashMap;

use crate::diag::Diag;
use crate::interp::{Interp, Val};
use crate::sir::{Const, FuncId, Inst, Program, ValueDef};
use crate::tyctx::TyCtx;

pub fn constant(v: &Val) -> Option<Const> {
    Some(match v {
        Val::Int(i) => Const::Int(*i),
        Val::Float(x) => Const::Float(*x),
        Val::Bool(b) => Const::Bool(*b),
        Val::Char(c) => Const::Char(*c),
        Val::Str(s) => Const::Str(s.to_string()),
        Val::Unit => Const::Unit,
        _ => return None,
    })
}

/// Evaluate every `comptime` expression of `prog` and replace its call by the value.
pub fn evaluate(prog: &mut Program, cx: &TyCtx, fuel: u64, diags: &mut Vec<Diag>) {
    if prog.comptime.is_empty() {
        return;
    }
    let mut values: HashMap<FuncId, Const> = HashMap::new();
    {
        let mut it = Interp::new(prog, cx);
        it.pure = true;
        for &(fid, span) in &prog.comptime {
            it.fuel = fuel;
            match it.call(fid, vec![]) {
                Ok(v) => match constant(&v) {
                    Some(c) => {
                        values.insert(fid, c);
                    }
                    None => diags.push(Diag::error("E0444", span, "a `comptime` value must be a number, boolean, character or text").note("compute a scalar, and build larger values from it in the program")),
                },
                Err(t) => {
                    let why = if t.msg.contains("budget") { "it ran out of steps".to_string() } else { t.msg };
                    diags.push(Diag::error("E0444", span, format!("`comptime` evaluation failed: {why}")));
                }
            }
        }
    }
    for f in &mut prog.funcs {
        for v in &mut f.values {
            if let ValueDef::Inst(Inst::Call(fid, args)) = &v.def
                && args.is_empty()
                && let Some(c) = values.get(fid)
            {
                v.def = ValueDef::Inst(Inst::Const(c.clone()));
            }
        }
    }
}
