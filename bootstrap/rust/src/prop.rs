//! Property tests: random inputs generated from the parameter types, and
//! shrinking of a failing input to a small one.
//!
//! Generation is deterministic (seeded by the property's name), so a failure
//! reproduces on every run. Inputs grow with the case number.

use std::collections::HashMap;
use std::rc::Rc;

use crate::interp::{Interp, Trap, Val, cmp_vals, subst_ro};
use crate::sir::{FuncId, Program};
use crate::tyctx::TyCtx;
use crate::types::{AdtKind, Builtin, FloatTy, Ty, TyId};

/// Cases run per property.
pub const CASES: u32 = 100;
/// Upper bound on candidate inputs tried while shrinking.
const SHRINK_BUDGET: u32 = 2000;

/// splitmix64.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Uniform in `0..n` (`n > 0`).
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }

    fn one_in(&mut self, n: u64) -> bool {
        self.below(n) == 0
    }
}

fn seed(name: &str) -> u64 {
    name.bytes().fold(0xCBF2_9CE4_8422_2325, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01B3))
}

fn int_range(cx: &TyCtx, t: TyId) -> (i128, i128) {
    match cx.get(t) {
        Ty::Int(it) if it.signed() => (-(1i128 << (it.bits() - 1)), (1i128 << (it.bits() - 1)) - 1),
        Ty::Int(it) => (0, (1i128 << it.bits()) - 1),
        _ => (i64::MIN as i128, i64::MAX as i128),
    }
}

const CHARS: &[char] = &['0', ' ', 'Z', 'é', 'ß', '中', '😀', '\n'];

struct Gen<'a> {
    cx: &'a TyCtx,
    rng: Rng,
}

impl Gen<'_> {
    /// A random value of type `t`; `size` bounds magnitudes and lengths.
    fn value(&mut self, t: TyId, size: u64) -> Result<Val, String> {
        let cx = self.cx;
        Ok(match cx.get(t) {
            Ty::Int(_) => {
                let (lo, hi) = int_range(cx, t);
                if self.rng.one_in(10) {
                    let edges = [0, 1, -1, lo, hi];
                    Val::Int(edges[self.rng.below(5) as usize].clamp(lo, hi))
                } else {
                    let n = self.rng.below(2 * size + 1) as i128 - size as i128;
                    Val::Int(n.clamp(lo, hi))
                }
            }
            Ty::Float(ft) => {
                let x = if self.rng.one_in(10) {
                    [0.0, 1.0, -1.0, 0.5][self.rng.below(4) as usize]
                } else {
                    let whole = self.rng.below(2 * size + 1) as f64 - size as f64;
                    whole + self.rng.below(1000) as f64 / 1000.0
                };
                Val::Float(if *ft == FloatTy::F32 { x as f32 as f64 } else { x })
            }
            Ty::Bool => Val::Bool(self.rng.one_in(2)),
            Ty::Char => Val::Char(self.char()),
            Ty::Str => {
                let n = self.rng.below(size / 2 + 1);
                Val::Str(Rc::from((0..n).map(|_| self.char()).collect::<String>()))
            }
            Ty::Unit => Val::Unit,
            Ty::Tuple(ts) => Val::Agg(Rc::new(ts.iter().map(|&t| self.value(t, size)).collect::<Result<_, _>>()?)),
            Ty::Builtin(Builtin::List, args) => Val::List(Rc::new(self.list(args[0], size)?)),
            Ty::Adt(id, args) => {
                let def = cx.adt(*id);
                let map: HashMap<String, TyId> = def.generics.iter().cloned().zip(args.iter().copied()).collect();
                match &def.kind {
                    // Distinct keys with no table: a map the library searches linearly
                    // and indexes when it is first changed.
                    AdtKind::Struct(_) if def.item.is_some() && matches!(def.name.as_str(), "Map" | "Set") => {
                        let mut keys = self.list(args[0], size)?;
                        keys.sort_by(cmp_vals);
                        keys.dedup_by(|a, b| cmp_vals(a, b).is_eq());
                        let none = || Val::List(Rc::new(vec![]));
                        if def.name == "Set" {
                            Val::Agg(Rc::new(vec![Val::List(Rc::new(keys)), none()]))
                        } else {
                            let values = keys.iter().map(|_| self.value(args[1], size)).collect::<Result<_, _>>()?;
                            Val::Agg(Rc::new(vec![Val::List(Rc::new(keys)), Val::List(Rc::new(values)), none()]))
                        }
                    }
                    AdtKind::Struct(fs) => Val::Agg(Rc::new(fs.iter().map(|f| self.value(subst_ro(cx, f.ty, &map), size)).collect::<Result<_, _>>()?)),
                    AdtKind::Enum(vs) => {
                        // Small sizes prefer variants without fields, so recursive types stay finite.
                        let leaves: Vec<usize> = (0..vs.len()).filter(|&i| vs[i].fields.is_empty()).collect();
                        let i = if size < 2 && !leaves.is_empty() { leaves[self.rng.below(leaves.len() as u64) as usize] } else { self.rng.below(vs.len() as u64) as usize };
                        let fields = vs[i].fields.iter().map(|f| self.value(subst_ro(cx, f.ty, &map), size / 2)).collect::<Result<_, _>>()?;
                        Val::Variant(i as u32, Rc::new(fields))
                    }
                }
            }
            _ => return Err(format!("cannot generate values of type `{}`", cx.show(t))),
        })
    }

    fn list(&mut self, elem: TyId, size: u64) -> Result<Vec<Val>, String> {
        let n = self.rng.below(size / 4 + 2);
        (0..n).map(|_| self.value(elem, size)).collect()
    }

    fn char(&mut self) -> char {
        if self.rng.one_in(8) { CHARS[self.rng.below(CHARS.len() as u64) as usize] } else { (b'a' + self.rng.below(26) as u8) as char }
    }
}

/// Simpler values than `v`, simplest first.
fn shrinks(cx: &TyCtx, v: &Val, t: TyId) -> Vec<Val> {
    let mut out = vec![];
    match (v, cx.get(t)) {
        (Val::Int(x), _) if *x != 0 => {
            let (lo, hi) = int_range(cx, t);
            let mut c = vec![0, x / 2, x - x.signum()];
            if *x < 0 {
                c.push(-x);
            }
            c.dedup();
            out.extend(c.into_iter().filter(|c| c != x && (lo..=hi).contains(c)).map(Val::Int));
        }
        (Val::Float(x), _) if *x != 0.0 && x.is_finite() => {
            for c in [0.0, x.trunc(), x / 2.0] {
                if c != *x {
                    out.push(Val::Float(c));
                }
            }
        }
        (Val::Bool(true), _) => out.push(Val::Bool(false)),
        (Val::Char(c), _) if *c != 'a' => out.push(Val::Char('a')),
        (Val::Str(s), _) if !s.is_empty() => {
            let cs: Vec<char> = s.chars().collect();
            out.push(Val::Str(Rc::from("")));
            for part in halves(&cs) {
                out.push(Val::Str(Rc::from(part.iter().collect::<String>())));
            }
            for i in 0..cs.len().min(16) {
                let mut d = cs.clone();
                d.remove(i);
                out.push(Val::Str(Rc::from(d.iter().collect::<String>())));
            }
            for i in 0..cs.len().min(16) {
                if cs[i] != 'a' {
                    let mut d = cs.clone();
                    d[i] = 'a';
                    out.push(Val::Str(Rc::from(d.iter().collect::<String>())));
                }
            }
        }
        (Val::List(xs), Ty::Builtin(_, args)) if !xs.is_empty() => {
            let elem = args[0];
            out.push(Val::List(Rc::new(vec![])));
            for part in halves(xs) {
                out.push(Val::List(Rc::new(part.to_vec())));
            }
            for i in 0..xs.len().min(32) {
                let mut d = xs.to_vec();
                d.remove(i);
                out.push(Val::List(Rc::new(d)));
            }
            for i in 0..xs.len().min(32) {
                for c in shrinks(cx, &xs[i], elem) {
                    let mut d = xs.to_vec();
                    d[i] = c;
                    out.push(Val::List(Rc::new(d)));
                }
            }
        }
        (Val::Agg(fs), Ty::Tuple(ts)) => out.extend(fields(cx, fs, ts).into_iter().map(|f| Val::Agg(Rc::new(f)))),
        (Val::Agg(fs), Ty::Adt(id, args)) => {
            let def = cx.adt(*id);
            if matches!(def.name.as_str(), "Map" | "Set") && def.item.is_some() {
                // Shrink only to empty: keys and values must stay aligned and sorted.
                if let Val::List(keys) = &fs[0]
                    && !keys.is_empty()
                {
                    out.push(Val::Agg(Rc::new(fs.iter().map(|_| Val::List(Rc::new(vec![]))).collect())));
                }
            } else if let AdtKind::Struct(defs) = &def.kind {
                let map: HashMap<String, TyId> = def.generics.iter().cloned().zip(args.iter().copied()).collect();
                let ts: Vec<TyId> = defs.iter().map(|f| subst_ro(cx, f.ty, &map)).collect();
                out.extend(fields(cx, fs, &ts).into_iter().map(|f| Val::Agg(Rc::new(f))));
            }
        }
        (Val::Variant(i, fs), Ty::Adt(id, args)) => {
            let def = cx.adt(*id);
            if let AdtKind::Enum(vs) = &def.kind {
                // A variant without fields that comes earlier is simpler.
                for (j, v) in vs.iter().enumerate() {
                    if v.fields.is_empty() && j as u32 != *i && (!fs.is_empty() || (j as u32) < *i) {
                        out.push(Val::Variant(j as u32, Rc::new(vec![])));
                    }
                }
                let map: HashMap<String, TyId> = def.generics.iter().cloned().zip(args.iter().copied()).collect();
                let ts: Vec<TyId> = vs[*i as usize].fields.iter().map(|f| subst_ro(cx, f.ty, &map)).collect();
                out.extend(fields(cx, fs, &ts).into_iter().map(|f| Val::Variant(*i, Rc::new(f))));
            }
        }
        _ => {}
    }
    out
}

fn halves<T>(xs: &[T]) -> Vec<&[T]> {
    if xs.len() < 2 {
        return vec![];
    }
    let mid = xs.len() / 2;
    vec![&xs[..mid], &xs[mid..]]
}

/// `fs` with one field replaced by each of its shrinks.
fn fields(cx: &TyCtx, fs: &[Val], ts: &[TyId]) -> Vec<Vec<Val>> {
    let mut out = vec![];
    for (i, t) in ts.iter().enumerate() {
        for c in shrinks(cx, &fs[i], *t) {
            let mut d = fs.to_vec();
            d[i] = c;
            out.push(d);
        }
    }
    out
}

/// Outcome of one property.
pub struct PropOutcome {
    pub result: Result<(), Trap>,
    /// Cases that ran.
    pub cases: u32,
}

/// Run a property over `CASES` generated inputs; on failure, shrink the
/// input and report it.
pub fn run(prog: &Program, cx: &TyCtx, name: &str, fid: FuncId, params: &[String]) -> PropOutcome {
    let tys = prog.func(fid).params.clone();
    let mut g = Gen { cx, rng: Rng(seed(name)) };
    let fails = |args: &[Val]| -> Option<Trap> { Interp::new(prog, cx).call(fid, args.to_vec()).err() };
    for case in 0..CASES {
        let size = case as u64;
        let args: Result<Vec<Val>, String> = tys.iter().map(|&t| g.value(t, size)).collect();
        let args = match args {
            Ok(a) => a,
            Err(msg) => return PropOutcome { result: Err(Trap { msg, trace: vec![] }), cases: case },
        };
        let Some(mut trap) = fails(&args) else { continue };
        // Shrink one argument at a time while the property still fails.
        let mut args = args;
        let (mut steps, mut tried) = (0u32, 0u32);
        'shrink: loop {
            for i in 0..args.len() {
                for c in shrinks(cx, &args[i], tys[i]) {
                    tried += 1;
                    if tried > SHRINK_BUDGET {
                        break 'shrink;
                    }
                    let mut next = args.clone();
                    next[i] = c;
                    if let Some(t) = fails(&next) {
                        args = next;
                        trap = t;
                        steps += 1;
                        continue 'shrink;
                    }
                }
            }
            break;
        }
        let it = Interp::new(prog, cx);
        let shown: Vec<String> = params.iter().zip(&args).zip(&tys).map(|((p, v), t)| {
                // Shown as in a literal: strings quoted.
                let mut s = format!("{p} = ");
                it.show_into(&mut s, v, *t, true);
                s
            })
            .collect();
        let msg = format!("falsified by {} (case {}, {steps} shrinks): {}", shown.join(", "), case + 1, trap.msg);
        return PropOutcome { result: Err(Trap { msg, trace: trap.trace }), cases: case + 1 };
    }
    PropOutcome { result: Ok(()), cases: CASES }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generation_is_deterministic_and_bounded() {
        let mut a = Rng(seed("p"));
        let mut b = Rng(seed("p"));
        assert!((0..100).all(|_| a.next() == b.next()));
        let mut r = Rng(1);
        assert!((0..1000).all(|_| r.below(7) < 7));
        assert_ne!(seed("a"), seed("b"));
    }

    #[test]
    fn halves_split_evenly() {
        assert_eq!(halves(&[1, 2, 3]), vec![&[1][..], &[2, 3][..]]);
        assert!(halves(&[1]).is_empty());
    }
}
