//! Pattern exhaustiveness and reachability (Maranget, "Warnings for pattern
//! matching", 2007): a pattern vector is *useful* with respect to a matrix of
//! earlier rows if some value matches it and none of the rows. A match is
//! exhaustive iff `_` is not useful after all arms; an arm is unreachable iff
//! it is not useful after the arms before it. Useful-ness also yields a
//! *witness*: a concrete missing pattern, reported back as a ready-to-insert arm.

use crate::ast::{self, ExprKind, PatKind, UnOp};
use crate::tyctx::TyCtx;
use crate::types::*;
use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq)]
pub enum Ctor {
    /// Enum variant by index.
    Variant(usize),
    /// The only constructor of a struct, tuple or `()`.
    Single,
    Bool(bool),
    Int(i128),
    /// Inclusive integer / char range.
    Range(i128, i128),
    Str(String),
    Float(u64),
}

#[derive(Clone, Debug)]
pub enum P {
    Wild,
    Ctor(Ctor, Vec<P>),
    Or(Vec<P>),
}

#[derive(Clone, Debug)]
pub enum Wit {
    Wild,
    Ctor(Ctor, Vec<Wit>),
}

fn covers(h: &Ctor, c: &Ctor) -> bool {
    match (h, c) {
        (Ctor::Range(lo, hi), Ctor::Int(x)) => lo <= x && x <= hi,
        (Ctor::Range(a, b), Ctor::Range(c, d)) => a <= c && d <= b,
        (Ctor::Int(x), Ctor::Range(c, d)) => c == d && x == c,
        _ => h == c,
    }
}

pub struct Matcher<'a> {
    pub cx: &'a mut TyCtx,
    /// Set when a pattern could not be interpreted (it had a type error);
    /// callers then skip coverage diagnostics to avoid follow-up noise.
    pub bad: bool,
}

impl<'a> Matcher<'a> {
    // ------------------------------------------------------------ type structure

    /// All constructors of a type, or `None` if there are infinitely many.
    fn all_ctors(&self, ty: TyId) -> Option<Vec<Ctor>> {
        match self.cx.get(ty) {
            Ty::Adt(id, _) => match &self.cx.adt(*id).kind {
                AdtKind::Enum(vs) => Some((0..vs.len()).map(Ctor::Variant).collect()),
                AdtKind::Struct(_) => Some(vec![Ctor::Single]),
            },
            Ty::Tuple(_) | Ty::Unit => Some(vec![Ctor::Single]),
            Ty::Bool => Some(vec![Ctor::Bool(false), Ctor::Bool(true)]),
            Ty::Never => Some(vec![]),
            _ => None,
        }
    }

    /// Field types of constructor `c` of type `ty`.
    fn arg_tys(&mut self, ty: TyId, c: &Ctor) -> Vec<TyId> {
        match (self.cx.get(ty).clone(), c) {
            (Ty::Adt(id, args), Ctor::Variant(i)) => {
                let def = self.cx.adt(id).clone();
                let map: HashMap<String, TyId> = def.generics.iter().cloned().zip(args).collect();
                match &def.kind {
                    AdtKind::Enum(vs) => vs[*i].fields.iter().map(|f| self.cx.subst(f.ty, &map)).collect(),
                    AdtKind::Struct(_) => vec![],
                }
            }
            (Ty::Adt(id, args), Ctor::Single) => {
                let def = self.cx.adt(id).clone();
                let map: HashMap<String, TyId> = def.generics.iter().cloned().zip(args).collect();
                match &def.kind {
                    AdtKind::Struct(fs) => fs.iter().map(|f| self.cx.subst(f.ty, &map)).collect(),
                    AdtKind::Enum(_) => vec![],
                }
            }
            (Ty::Tuple(ts), Ctor::Single) => ts,
            _ => vec![],
        }
    }

    // ------------------------------------------------------------ lowering

    /// Lower a type-checked pattern. Anything that cannot be interpreted
    /// (e.g. after a type error) becomes `_`, so no spurious warnings follow.
    pub fn lower(&mut self, pat: &ast::Pat, ty: TyId) -> P {
        match &pat.kind {
            PatKind::Wild | PatKind::Bind(_) => P::Wild,
            PatKind::Error => self.bad(),
            PatKind::Lit(e) => lit_ctor(e).map_or(P::Wild, |c| P::Ctor(c, vec![])),
            PatKind::Range { lo, hi, inclusive } => match (int_of(lo), int_of(hi)) {
                (Some(a), Some(b)) => P::Ctor(Ctor::Range(a, if *inclusive { b } else { b - 1 }), vec![]),
                _ => P::Wild,
            },
            PatKind::Tuple(ps) => {
                let tys = match self.cx.get(ty) {
                    Ty::Tuple(ts) if ts.len() == ps.len() => ts.clone(),
                    _ => return self.bad(),
                };
                P::Ctor(Ctor::Single, ps.iter().zip(tys).map(|(p, t)| self.lower(p, t)).collect())
            }
            PatKind::Path(path) => self.lower_variant(&path.last().unwrap().name, &[], ty),
            PatKind::Variant { path, args } => self.lower_variant(&path.last().unwrap().name, args, ty),
            PatKind::Struct { path, fields, .. } => {
                let name = &path.last().unwrap().name;
                let (ctor, names) = match self.cx.get(ty).clone() {
                    Ty::Adt(id, _) => match &self.cx.adt(id).kind {
                        AdtKind::Struct(fs) => (Ctor::Single, fs.iter().map(|f| f.name.clone()).collect::<Vec<_>>()),
                        AdtKind::Enum(vs) => match vs.iter().position(|v| &v.name == name) {
                            Some(i) => (Ctor::Variant(i), vs[i].fields.iter().map(|f| f.name.clone()).collect()),
                            None => return self.bad(),
                        },
                    },
                    _ => return self.bad(),
                };
                let tys = self.arg_tys(ty, &ctor);
                let args = names
                    .iter()
                    .zip(tys)
                    .map(|(n, t)| match fields.iter().find(|(f, _)| &f.name == n) {
                        Some((_, Some(sub))) => self.lower(sub, t),
                        _ => P::Wild,
                    })
                    .collect();
                P::Ctor(ctor, args)
            }
            PatKind::Or(alts) => P::Or(alts.iter().map(|a| self.lower(a, ty)).collect()),
        }
    }

    fn bad(&mut self) -> P {
        self.bad = true;
        P::Wild
    }

    fn lower_variant(&mut self, name: &str, args: &[ast::Pat], ty: TyId) -> P {
        let Ty::Adt(id, _) = self.cx.get(ty).clone() else { return self.bad() };
        let Some((i, v)) = self.cx.adt(id).variant(name).map(|(i, v)| (i, v.clone())) else { return self.bad() };
        let ctor = Ctor::Variant(i);
        let tys = self.arg_tys(ty, &ctor);
        if !v.named && args.len() != v.fields.len() {
            return self.bad();
        }
        let subs = if args.is_empty() { tys.iter().map(|_| P::Wild).collect() } else { args.iter().zip(tys).map(|(p, t)| self.lower(p, t)).collect() };
        P::Ctor(ctor, subs)
    }

    // ------------------------------------------------------------ usefulness

    fn specialize(rows: &[Vec<P>], c: &Ctor, arity: usize) -> Vec<Vec<P>> {
        let mut out = vec![];
        for row in rows {
            Self::specialize_row(row, c, arity, &mut out);
        }
        out
    }

    fn specialize_row(row: &[P], c: &Ctor, arity: usize, out: &mut Vec<Vec<P>>) {
        match &row[0] {
            P::Wild => {
                let mut r = vec![P::Wild; arity];
                r.extend_from_slice(&row[1..]);
                out.push(r);
            }
            P::Ctor(h, args) => {
                if covers(h, c) {
                    let mut r = if args.len() == arity { args.clone() } else { vec![P::Wild; arity] };
                    r.extend_from_slice(&row[1..]);
                    out.push(r);
                }
            }
            P::Or(alts) => {
                for a in alts {
                    let mut r = vec![a.clone()];
                    r.extend_from_slice(&row[1..]);
                    Self::specialize_row(&r, c, arity, out);
                }
            }
        }
    }

    fn default_rows(rows: &[Vec<P>]) -> Vec<Vec<P>> {
        let mut out = vec![];
        fn go(row: &[P], out: &mut Vec<Vec<P>>) {
            match &row[0] {
                P::Wild => out.push(row[1..].to_vec()),
                P::Ctor(..) => {}
                P::Or(alts) => {
                    for a in alts {
                        let mut r = vec![a.clone()];
                        r.extend_from_slice(&row[1..]);
                        go(&r, out);
                    }
                }
            }
        }
        for row in rows {
            go(row, &mut out);
        }
        out
    }

    fn heads(rows: &[Vec<P>]) -> Vec<Ctor> {
        fn go(p: &P, out: &mut Vec<Ctor>) {
            match p {
                P::Ctor(c, _) => out.push(c.clone()),
                P::Or(alts) => alts.iter().for_each(|a| go(a, out)),
                P::Wild => {}
            }
        }
        let mut out = vec![];
        for r in rows {
            go(&r[0], &mut out);
        }
        out
    }

    /// `Some(witness)` if `v` matches a value that no row of `rows` matches.
    pub fn useful(&mut self, rows: &[Vec<P>], v: &[P], tys: &[TyId]) -> Option<Vec<Wit>> {
        if v.is_empty() {
            return if rows.is_empty() { Some(vec![]) } else { None };
        }
        match &v[0] {
            P::Or(alts) => {
                for a in alts {
                    let mut nv = vec![a.clone()];
                    nv.extend_from_slice(&v[1..]);
                    if let Some(w) = self.useful(rows, &nv, tys) {
                        return Some(w);
                    }
                }
                None
            }
            P::Ctor(c, args) => {
                let sub = self.arg_tys(tys[0], c);
                let arity = args.len();
                let m = Self::specialize(rows, c, arity);
                let mut nv = args.clone();
                nv.extend_from_slice(&v[1..]);
                let mut ntys = if sub.len() == arity { sub } else { vec![self.cx.common.error; arity] };
                ntys.extend_from_slice(&tys[1..]);
                self.useful(&m, &nv, &ntys).map(|w| rebuild(c.clone(), arity, w))
            }
            P::Wild => {
                let heads = Self::heads(rows);
                let all = self.all_ctors(tys[0]);
                if let Some(all) = &all
                    && all.iter().all(|c| heads.iter().any(|h| covers(h, c)))
                {
                    for c in all {
                        let sub = self.arg_tys(tys[0], c);
                        let arity = sub.len();
                        let m = Self::specialize(rows, c, arity);
                        let mut nv = vec![P::Wild; arity];
                        nv.extend_from_slice(&v[1..]);
                        let mut ntys = sub;
                        ntys.extend_from_slice(&tys[1..]);
                        if let Some(w) = self.useful(&m, &nv, &ntys) {
                            return Some(rebuild(c.clone(), arity, w));
                        }
                    }
                    return None;
                }
                let d = Self::default_rows(rows);
                let mut w = self.useful(&d, &v[1..], &tys[1..])?;
                let head = match all.and_then(|all| all.into_iter().find(|c| !heads.iter().any(|h| covers(h, c)))) {
                    Some(c) => {
                        let n = self.arg_tys(tys[0], &c).len();
                        Wit::Ctor(c, vec![Wit::Wild; n])
                    }
                    None => Wit::Wild,
                };
                w.insert(0, head);
                Some(w)
            }
        }
    }

    // ------------------------------------------------------------ reporting

    /// Up to `limit` missing patterns, rendered as Siqod source.
    pub fn missing(&mut self, rows: &[P], ty: TyId, limit: usize) -> Vec<String> {
        let mut m: Vec<Vec<P>> = rows.iter().map(|p| vec![p.clone()]).collect();
        let mut out = vec![];
        while out.len() < limit {
            let Some(w) = self.useful(&m, &[P::Wild], &[ty]) else { break };
            let text = self.show(&w[0], ty);
            let as_pat = wit_to_pat(&w[0]);
            out.push(text);
            if matches!(w[0], Wit::Wild) {
                break;
            }
            m.push(vec![as_pat]);
        }
        out
    }

    pub fn show(&mut self, w: &Wit, ty: TyId) -> String {
        match w {
            Wit::Wild => "_".into(),
            Wit::Ctor(c, args) => {
                let tys = self.arg_tys(ty, c);
                let parts: Vec<String> = args.iter().zip(tys.iter().copied().chain(std::iter::repeat(self.cx.common.error))).map(|(a, t)| self.show(a, t)).collect();
                match (self.cx.get(ty).clone(), c) {
                    (Ty::Adt(id, _), Ctor::Variant(i)) => {
                        let def = self.cx.adt(id).clone();
                        let AdtKind::Enum(vs) = &def.kind else { return "_".into() };
                        let v = &vs[*i];
                        if v.fields.is_empty() {
                            v.name.clone()
                        } else if v.named {
                            let fs: Vec<String> = v.fields.iter().zip(&parts).filter(|(_, p)| p.as_str() != "_").map(|(f, p)| format!("{}: {p}", f.name)).collect();
                            if fs.is_empty() { format!("{} {{ .. }}", v.name) } else { format!("{} {{ {}, .. }}", v.name, fs.join(", ")) }
                        } else {
                            format!("{}({})", v.name, parts.join(", "))
                        }
                    }
                    (Ty::Adt(id, _), Ctor::Single) => {
                        let def = self.cx.adt(id).clone();
                        let AdtKind::Struct(fs) = &def.kind else { return "_".into() };
                        let named: Vec<String> = fs.iter().zip(&parts).filter(|(_, p)| p.as_str() != "_").map(|(f, p)| format!("{}: {p}", f.name)).collect();
                        if named.is_empty() { format!("{} {{ .. }}", def.name) } else { format!("{} {{ {}, .. }}", def.name, named.join(", ")) }
                    }
                    (Ty::Unit, _) => "()".into(),
                    (_, Ctor::Single) => format!("({})", parts.join(", ")),
                    (_, Ctor::Bool(b)) => b.to_string(),
                    _ => "_".into(),
                }
            }
        }
    }
}

fn rebuild(c: Ctor, arity: usize, mut w: Vec<Wit>) -> Vec<Wit> {
    let rest = w.split_off(arity.min(w.len()));
    let mut out = vec![Wit::Ctor(c, w)];
    out.extend(rest);
    out
}

fn wit_to_pat(w: &Wit) -> P {
    match w {
        Wit::Wild => P::Wild,
        Wit::Ctor(c, args) => P::Ctor(c.clone(), args.iter().map(wit_to_pat).collect()),
    }
}

fn int_of(e: &ast::Expr) -> Option<i128> {
    match &e.kind {
        ExprKind::Int(v) => i128::try_from(*v).ok(),
        ExprKind::Char(c) => Some(*c as i128),
        ExprKind::Unary { op: UnOp::Neg, expr } => int_of(expr).map(|v| -v),
        _ => None,
    }
}

fn lit_ctor(e: &ast::Expr) -> Option<Ctor> {
    Some(match &e.kind {
        ExprKind::Bool(b) => Ctor::Bool(*b),
        ExprKind::Str(parts) => {
            let mut s = String::new();
            for p in parts {
                match p {
                    ast::StrPart::Lit(l) => s.push_str(l),
                    ast::StrPart::Expr(_) => return None,
                }
            }
            Ctor::Str(s)
        }
        ExprKind::Float(f) => Ctor::Float(f.to_bits()),
        ExprKind::Unary { op: UnOp::Neg, expr } if matches!(expr.kind, ExprKind::Float(_)) => {
            let ExprKind::Float(f) = expr.kind else { unreachable!() };
            Ctor::Float((-f).to_bits())
        }
        _ => Ctor::Int(int_of(e)?),
    })
}
