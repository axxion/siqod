//! Semantic types. Types are hash-consed: every distinct type is stored once
//! and referred to by a `TyId`, so equality is an integer compare.

use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TyId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum IntTy {
    I8,
    I16,
    I32,
    I64,
    U8,
    U16,
    U32,
    U64,
}

impl IntTy {
    pub fn bits(self) -> u32 {
        match self {
            IntTy::I8 | IntTy::U8 => 8,
            IntTy::I16 | IntTy::U16 => 16,
            IntTy::I32 | IntTy::U32 => 32,
            IntTy::I64 | IntTy::U64 => 64,
        }
    }

    pub fn signed(self) -> bool {
        matches!(self, IntTy::I8 | IntTy::I16 | IntTy::I32 | IntTy::I64)
    }

    pub fn name(self) -> &'static str {
        match self {
            IntTy::I8 => "I8",
            IntTy::I16 => "I16",
            IntTy::I32 => "I32",
            IntTy::I64 => "Int",
            IntTy::U8 => "U8",
            IntTy::U16 => "U16",
            IntTy::U32 => "U32",
            IntTy::U64 => "U64",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FloatTy {
    F32,
    F64,
}

/// Built-in generic type constructors implemented by the compiler/runtime.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Builtin {
    List,
    Array,
    Slice,
    Ref,
    Weak,
    Shared,
    Atomic,
    Ptr,
    Vec,
    Arena,
    Pool,
    Range,
}

impl Builtin {
    pub const ALL: &[(&str, Builtin, usize)] = &[
        ("List", Builtin::List, 1),
        ("Array", Builtin::Array, 2),
        ("Slice", Builtin::Slice, 1),
        ("Ref", Builtin::Ref, 1),
        ("Weak", Builtin::Weak, 1),
        ("Shared", Builtin::Shared, 1),
        ("Atomic", Builtin::Atomic, 1),
        ("Ptr", Builtin::Ptr, 1),
        ("Vec", Builtin::Vec, 2),
        ("Arena", Builtin::Arena, 0),
        ("Pool", Builtin::Pool, 1),
        ("Range", Builtin::Range, 1),
    ];

    pub fn name(self) -> &'static str {
        Builtin::ALL.iter().find(|(_, b, _)| *b == self).unwrap().0
    }

    pub fn arity(self) -> usize {
        Builtin::ALL.iter().find(|(_, b, _)| *b == self).unwrap().2
    }

    /// Index of a const (non-type) generic argument, e.g. `Array[T, 16]`.
    pub fn const_arg(self) -> Option<usize> {
        match self {
            Builtin::Array | Builtin::Vec => Some(1),
            _ => None,
        }
    }
}

/// The lanes of a SIMD vector type (`docs/design.md` §11).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Lane {
    U8,
    I32,
    I64,
    F32,
    F64,
}

/// The SIMD vector types: 128 bits of lanes, each `Ty::Builtin(Builtin::Vec, [lane, Const(count)])`.
pub const VECTORS: &[(&str, Lane, u64)] = &[("U8x16", Lane::U8, 16), ("I32x4", Lane::I32, 4), ("I64x2", Lane::I64, 2), ("F32x4", Lane::F32, 4), ("F64x2", Lane::F64, 2)];

impl Lane {
    pub fn ty(self) -> Ty {
        match self {
            Lane::U8 => Ty::Int(IntTy::U8),
            Lane::I32 => Ty::Int(IntTy::I32),
            Lane::I64 => Ty::Int(IntTy::I64),
            Lane::F32 => Ty::Float(FloatTy::F32),
            Lane::F64 => Ty::Float(FloatTy::F64),
        }
    }

    pub fn of(t: &Ty) -> Option<Lane> {
        Some(match t {
            Ty::Int(IntTy::U8) => Lane::U8,
            Ty::Int(IntTy::I32) => Lane::I32,
            Ty::Int(IntTy::I64) => Lane::I64,
            Ty::Float(FloatTy::F32) => Lane::F32,
            Ty::Float(FloatTy::F64) => Lane::F64,
            _ => return None,
        })
    }

    pub fn bits(self) -> u32 {
        match self {
            Lane::U8 => 8,
            Lane::I32 | Lane::F32 => 32,
            Lane::I64 | Lane::F64 => 64,
        }
    }

    pub fn float(self) -> bool {
        matches!(self, Lane::F32 | Lane::F64)
    }

    pub fn count(self) -> u32 {
        128 / self.bits()
    }

    /// The name of the vector type with these lanes.
    pub fn name(self) -> &'static str {
        VECTORS.iter().find(|v| v.1 == self).unwrap().0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct AdtId(pub u32);

/// Effect set, sorted and deduplicated. Lowercase generic effect variables are kept by name.
pub type Effects = Vec<String>;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Ty {
    Int(IntTy),
    Float(FloatTy),
    Bool,
    Char,
    Str,
    Bytes,
    Unit,
    Never,
    Tuple(Vec<TyId>),
    /// User-defined (or prelude, like `Opt`/`Res`) struct or enum.
    Adt(AdtId, Vec<TyId>),
    Builtin(Builtin, Vec<TyId>),
    /// Compile-time constant generic argument (`Array[U8, 4096]`).
    Const(u64),
    Fn { params: Vec<TyId>, ret: TyId, effects: Effects },
    /// Generic type parameter, by name, of the enclosing declaration.
    Param(String),
    /// `dyn Trait`, by trait name.
    Dyn(String),
    /// Inference variable (used by the type checker).
    Var(u32),
    Error,
}

#[derive(Clone, Debug)]
pub struct FieldDef {
    pub name: String,
    pub ty: TyId,
    pub public: bool,
}

#[derive(Clone, Debug)]
pub struct VariantDef {
    pub name: String,
    /// Tuple variants have empty names; struct variants have named fields.
    pub fields: Vec<FieldDef>,
    pub named: bool,
}

#[derive(Clone, Debug)]
pub enum AdtKind {
    Struct(Vec<FieldDef>),
    Enum(Vec<VariantDef>),
}

#[derive(Clone, Debug)]
pub struct AdtDef {
    pub name: String,
    pub generics: Vec<String>,
    pub kind: AdtKind,
    /// Module item index, or `None` for prelude types.
    pub item: Option<u32>,
    pub public: bool,
    /// `@layout(c)`: fields laid out as in C; `Some(true)` when also `@packed`.
    pub c_layout: Option<bool>,
}

impl AdtDef {
    pub fn variant(&self, name: &str) -> Option<(usize, &VariantDef)> {
        match &self.kind {
            AdtKind::Enum(vs) => vs.iter().enumerate().find(|(_, v)| v.name == name),
            AdtKind::Struct(_) => None,
        }
    }
}

/// Type interner.
#[derive(Default)]
pub struct Types {
    list: Vec<Ty>,
    map: HashMap<Ty, TyId>,
}

impl Types {
    pub fn intern(&mut self, ty: Ty) -> TyId {
        if let Some(&id) = self.map.get(&ty) {
            return id;
        }
        let id = TyId(self.list.len() as u32);
        self.list.push(ty.clone());
        self.map.insert(ty, id);
        id
    }

    pub fn get(&self, id: TyId) -> &Ty {
        &self.list[id.0 as usize]
    }
}

/// Common type ids, interned up front.
#[derive(Clone, Copy)]
pub struct Common {
    pub int: TyId,
    pub float: TyId,
    pub bool: TyId,
    pub char: TyId,
    pub str: TyId,
    pub bytes: TyId,
    pub unit: TyId,
    pub never: TyId,
    pub error: TyId,
}

impl Common {
    pub fn new(t: &mut Types) -> Common {
        Common {
            int: t.intern(Ty::Int(IntTy::I64)),
            float: t.intern(Ty::Float(FloatTy::F64)),
            bool: t.intern(Ty::Bool),
            char: t.intern(Ty::Char),
            str: t.intern(Ty::Str),
            bytes: t.intern(Ty::Bytes),
            unit: t.intern(Ty::Unit),
            never: t.intern(Ty::Never),
            error: t.intern(Ty::Error),
        }
    }
}

/// Render a type the way it is written in Siqod source.
pub fn display(types: &Types, adts: &[AdtDef], id: TyId) -> String {
    let list = |ids: &[TyId]| ids.iter().map(|&i| display(types, adts, i)).collect::<Vec<_>>().join(", ");
    match types.get(id) {
        Ty::Int(i) => i.name().into(),
        Ty::Float(FloatTy::F32) => "F32".into(),
        Ty::Float(FloatTy::F64) => "Float".into(),
        Ty::Bool => "Bool".into(),
        Ty::Char => "Char".into(),
        Ty::Str => "Str".into(),
        Ty::Bytes => "Bytes".into(),
        Ty::Unit => "()".into(),
        Ty::Never => "Never".into(),
        Ty::Tuple(ts) => format!("({})", list(ts)),
        Ty::Adt(a, args) => {
            let name = &adts[a.0 as usize].name;
            if args.is_empty() { name.clone() } else { format!("{name}[{}]", list(args)) }
        }
        Ty::Builtin(Builtin::Vec, args) if args.len() == 2 && Lane::of(types.get(args[0])).is_some() => Lane::of(types.get(args[0])).unwrap().name().into(),
        Ty::Builtin(b, args) => {
            if args.is_empty() {
                b.name().into()
            } else {
                format!("{}[{}]", b.name(), list(args))
            }
        }
        Ty::Const(n) => n.to_string(),
        Ty::Fn { params, ret, effects } => {
            let mut s = format!("|{}| -> {}", list(params), display(types, adts, *ret));
            for e in effects {
                s.push_str(" !");
                s.push_str(e);
            }
            s
        }
        Ty::Param(n) => n.clone(),
        Ty::Dyn(t) => format!("dyn {t}"),
        Ty::Var(v) => format!("?{v}"),
        Ty::Error => "{unknown}".into(),
    }
}
