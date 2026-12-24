//! Compile-time evaluation of simple constant expressions: literals,
//! arithmetic, comparisons and logic over known values. Used to check
//! contracts statically when every input is a literal. Anything it cannot
//! decide (calls, overflow, unknown names) yields `None`.

use crate::ast::{BinOp, Expr, ExprKind, StrPart, UnOp};

#[derive(Clone, Debug, PartialEq)]
pub enum Val {
    Int(i128),
    Float(f64),
    Bool(bool),
    Str(String),
    Char(char),
}

impl std::fmt::Display for Val {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Val::Int(v) => write!(f, "{v}"),
            Val::Float(v) => write!(f, "{v:?}"),
            Val::Bool(v) => write!(f, "{v}"),
            Val::Str(v) => write!(f, "{v:?}"),
            Val::Char(v) => write!(f, "{v:?}"),
        }
    }
}

/// Whether running `e` may stop the program (overflow, a shift out of range, a division by zero, a call, an index): an
/// operand like that is not folded away. What `eval` computes did not stop.
fn may_trap(e: &Expr, env: &dyn Fn(&str) -> Option<Val>) -> bool {
    use BinOp::*;
    if eval(e, env).is_some() {
        return false;
    }
    match &e.kind {
        ExprKind::Int(_) | ExprKind::Float(_) | ExprKind::Bool(_) | ExprKind::Char(_) | ExprKind::Ident(_) => false,
        ExprKind::Str(parts) => parts.iter().any(|p| matches!(p, StrPart::Expr(_))),
        ExprKind::Unary { op, expr } => matches!(op, UnOp::Neg) || may_trap(expr, env),
        ExprKind::Binary { op: Add | Sub | Mul | Div | Rem | Pow | Shl | Shr, .. } => true,
        ExprKind::Binary { lhs, rhs, .. } => may_trap(lhs, env) || may_trap(rhs, env),
        _ => true,
    }
}

pub fn eval(e: &Expr, env: &dyn Fn(&str) -> Option<Val>) -> Option<Val> {
    Some(match &e.kind {
        ExprKind::Int(v) => Val::Int(i128::try_from(*v).ok()?),
        ExprKind::Float(v) => Val::Float(*v),
        ExprKind::Bool(b) => Val::Bool(*b),
        ExprKind::Char(c) => Val::Char(*c),
        ExprKind::Str(parts) => {
            let mut s = String::new();
            for p in parts {
                match p {
                    StrPart::Lit(l) => s.push_str(l),
                    StrPart::Expr(_) => return None,
                }
            }
            Val::Str(s)
        }
        ExprKind::Ident(n) => env(n)?,
        ExprKind::Unary { op, expr } => match (op, eval(expr, env)?) {
            (UnOp::Neg, Val::Int(v)) => Val::Int(v.checked_neg()?),
            (UnOp::Neg, Val::Float(v)) => Val::Float(-v),
            (UnOp::Not, Val::Bool(b)) => Val::Bool(!b),
            (UnOp::BitNot, Val::Int(v)) => Val::Int(!v),
            _ => return None,
        },
        ExprKind::Binary { op: BinOp::And, lhs, rhs } => match eval(lhs, env) {
            Some(Val::Bool(false)) => Val::Bool(false),
            Some(Val::Bool(true)) => eval(rhs, env)?,
            // `unknown and false` is false, unless the unknown may stop the program: it runs first.
            _ => match eval(rhs, env)? {
                Val::Bool(false) if !may_trap(lhs, env) => Val::Bool(false),
                _ => return None,
            },
        },
        ExprKind::Binary { op: BinOp::Or, lhs, rhs } => match eval(lhs, env) {
            Some(Val::Bool(true)) => Val::Bool(true),
            Some(Val::Bool(false)) => eval(rhs, env)?,
            _ => match eval(rhs, env)? {
                Val::Bool(true) if !may_trap(lhs, env) => Val::Bool(true),
                _ => return None,
            },
        },
        ExprKind::Binary { op, lhs, rhs } => binary(*op, eval(lhs, env)?, eval(rhs, env)?)?,
        _ => return None,
    })
}

fn binary(op: BinOp, a: Val, b: Val) -> Option<Val> {
    use BinOp::*;
    Some(match (a, b) {
        (Val::Int(x), Val::Int(y)) => match op {
            Add => Val::Int(x.checked_add(y)?),
            Sub => Val::Int(x.checked_sub(y)?),
            Mul => Val::Int(x.checked_mul(y)?),
            Div => Val::Int(x.checked_div(y)?),
            Rem => Val::Int(x.checked_rem(y)?),
            BitAnd => Val::Int(x & y),
            BitOr => Val::Int(x | y),
            BitXor => Val::Int(x ^ y),
            Shl => Val::Int(x.checked_shl(u32::try_from(y).ok()?)?),
            Shr => Val::Int(x.checked_shr(u32::try_from(y).ok()?)?),
            _ => Val::Bool(cmp(op, x.partial_cmp(&y)?)?),
        },
        (Val::Float(x), Val::Float(y)) => match op {
            Add => Val::Float(x + y),
            Sub => Val::Float(x - y),
            Mul => Val::Float(x * y),
            Div => Val::Float(x / y),
            Rem => Val::Float(x % y),
            _ => Val::Bool(cmp(op, x.partial_cmp(&y)?)?),
        },
        (Val::Bool(x), Val::Bool(y)) => Val::Bool(cmp(op, x.cmp(&y))?),
        (Val::Char(x), Val::Char(y)) => Val::Bool(cmp(op, x.cmp(&y))?),
        (Val::Str(x), Val::Str(y)) => Val::Bool(cmp(op, x.cmp(&y))?),
        _ => return None,
    })
}

fn cmp(op: BinOp, o: std::cmp::Ordering) -> Option<bool> {
    use std::cmp::Ordering::*;
    Some(match op {
        BinOp::Eq => o == Equal,
        BinOp::Ne => o != Equal,
        BinOp::Lt => o == Less,
        BinOp::Le => o != Greater,
        BinOp::Gt => o == Greater,
        BinOp::Ge => o != Less,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::source::SourceFile;

    fn ev(src: &str, x: Option<Val>) -> Option<Val> {
        let f = SourceFile::new("t.sq", format!("const C = {src}\n"));
        let mut d = vec![];
        let m = crate::parser::parse(&f, &mut d);
        let crate::ast::ItemKind::Const(c) = &m.items[0].kind else { panic!() };
        eval(&c.value, &|n| if n == "x" { x.clone() } else { None })
    }

    #[test]
    fn arithmetic_and_logic() {
        assert_eq!(ev("1 + 2 * 3", None), Some(Val::Int(7)));
        assert_eq!(ev("x >= 0.0", Some(Val::Float(-1.0))), Some(Val::Bool(false)));
        assert_eq!(ev("x > 0 and x < 10", Some(Val::Int(5))), Some(Val::Bool(true)));
        assert_eq!(ev("y > 0 and false", None), Some(Val::Bool(false)));
        assert_eq!(ev("y > 0", None), None);
        assert_eq!(ev("1 / 0", None), None);
        assert_eq!(ev("1 / 0 == 0 or true", None), None);
        assert_eq!(ev("y + 1 > 0 and false", None), None);
        assert_eq!(ev("y > 0 or true", None), Some(Val::Bool(true)));
    }
}
