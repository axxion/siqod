//! Type context: collects every declaration of a module into semantic form
//! (struct/enum layouts, function signatures, aliases, constants) and lowers
//! syntactic types (`ast::Type`) into interned `TyId`s.

use std::collections::{HashMap, HashSet};

use crate::ast::{self, ItemKind, ParamMode, TypeArg, TypeKind, Vis};
use crate::diag::Diag;
use crate::source::Span;
use crate::types::*;

/// Traits that `@derive(...)` can implement automatically.
pub const DERIVABLE: &[&str] = &["Eq", "Ord", "Hash", "Show", "Clone", "Default", "Json"];

/// The prelude is ordinary Siqod source, compiled before every module.
pub const PRELUDE: &str = include_str!("../std/prelude_traits.sq");

#[derive(Clone, Debug)]
pub struct ParamSig {
    pub name: String,
    pub mode: ParamMode,
    pub ty: TyId,
}

#[derive(Clone, Debug)]
pub struct GenericSig {
    pub name: String,
    /// Trait names the parameter must implement.
    pub bounds: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct FnSig {
    pub name: String,
    pub generics: Vec<GenericSig>,
    pub effect_params: Vec<String>,
    /// `self` parameter mode, for methods.
    pub self_mode: Option<ParamMode>,
    pub params: Vec<ParamSig>,
    pub ret: TyId,
    pub effects: Effects,
    pub public: bool,
    pub is_extern: bool,
    /// A foreign function taking more arguments after `params` (`...`).
    pub variadic: bool,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct TraitMethod {
    pub sig: FnSig,
    pub has_default: bool,
}

#[derive(Clone, Debug)]
pub struct TraitDef {
    pub name: String,
    pub generics: Vec<String>,
    pub supertraits: Vec<String>,
    /// Module item index; `None` for prelude traits.
    pub item: Option<u32>,
    pub methods: Vec<TraitMethod>,
}

impl TraitDef {
    pub fn method(&self, name: &str) -> Option<&TraitMethod> {
        self.methods.iter().find(|m| m.sig.name == name)
    }
}

#[derive(Clone, Debug)]
pub struct ImplDef {
    pub generics: Vec<GenericSig>,
    pub trait_: Option<String>,
    pub trait_args: Vec<TyId>,
    /// Implementing type; may mention the impl's generic parameters.
    pub target: TyId,
    pub methods: Vec<FnSig>,
    pub item: u32,
    pub span: Span,
}

/// Outermost type constructor, used to find impls for a receiver.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Head {
    Adt(AdtId),
    Builtin(Builtin),
    /// A SIMD vector type, by its lanes.
    Vector(crate::types::Lane),
    Int(IntTy),
    Float(FloatTy),
    Bool,
    Char,
    Str,
    Bytes,
    Unit,
    Tuple,
    Fn,
}

struct AliasDef {
    generics: Vec<String>,
    item: u32,
    /// Lowered target; `None` while not yet lowered.
    ty: Option<TyId>,
    lowering: bool,
}

pub struct TyCtx {
    pub types: Types,
    pub common: Common,
    pub adts: Vec<AdtDef>,
    pub adt_by_name: HashMap<String, AdtId>,
    pub fns: HashMap<String, FnSig>,
    pub consts: HashMap<String, Option<TyId>>,
    pub traits: HashMap<String, TraitDef>,
    pub impls: Vec<ImplDef>,
    /// Traits implemented through `@derive(...)`.
    pub derives: HashMap<AdtId, Vec<String>>,
    aliases: HashMap<String, AliasDef>,
    pub opt: AdtId,
    pub res: AdtId,
}

/// Lowering environment: generics in scope and the meaning of `Self`.
#[derive(Clone, Default)]
pub struct Env {
    pub generics: Vec<String>,
    pub effect_params: Vec<String>,
    pub self_ty: Option<TyId>,
}

/// Field offsets, size and alignment of a `@layout(c)` struct.
#[derive(Clone, Debug, PartialEq)]
pub struct CLayout {
    pub fields: Vec<(u32, TyId)>,
    pub size: u32,
    pub align: u32,
}

/// `Some(packed)` for an item marked `@layout(c)`.
fn c_layout_attr(item: &ast::Item) -> Option<bool> {
    let a = item.attrs.iter().find(|a| a.name.name == "layout")?;
    match &a.args.first()?.kind {
        ast::ExprKind::Ident(n) if n == "c" => Some(item.has_attr("packed")),
        _ => None,
    }
}

impl TyCtx {
    /// The C layout of a `@layout(c)` struct: each field at the next multiple
    /// of its alignment (1 when packed), the size rounded up to the largest.
    pub fn c_layout(&self, t: TyId) -> Option<CLayout> {
        let Ty::Adt(id, _) = self.get(t) else { return None };
        let def = self.adt(*id);
        let packed = def.c_layout?;
        let AdtKind::Struct(fs) = &def.kind else { return None };
        let (mut at, mut align) = (0u32, 1u32);
        let mut fields = vec![];
        for f in fs {
            let size = self.scalar_size(f.ty)?;
            let a = if packed { 1 } else { size };
            at = at.next_multiple_of(a);
            fields.push((at, f.ty));
            at += size;
            align = align.max(a);
        }
        Some(CLayout { fields, size: at.next_multiple_of(align), align })
    }

    /// Size of a value in raw memory: a scalar or a `@layout(c)` struct.
    pub fn mem_size(&self, t: TyId) -> Option<u32> {
        self.scalar_size(t).or_else(|| self.c_layout(t).map(|l| l.size))
    }

    /// Size in bytes of a value stored through `Ptr[T]`: numbers, `Bool`,
    /// `Char` and pointers, laid out as in C.
    pub fn scalar_size(&self, t: TyId) -> Option<u32> {
        Some(match self.get(t) {
            Ty::Int(i) => i.bits() / 8,
            Ty::Float(crate::types::FloatTy::F32) | Ty::Char => 4,
            Ty::Float(_) | Ty::Builtin(crate::types::Builtin::Ptr, _) => 8,
            Ty::Bool => 1,
            _ => return None,
        })
    }

    pub fn new() -> TyCtx {
        let mut types = Types::default();
        let common = Common::new(&mut types);
        let t = types.intern(Ty::Param("T".into()));
        let e = types.intern(Ty::Param("E".into()));
        let field = |ty| FieldDef { name: String::new(), ty, public: true };
        let opt = AdtDef {
            name: "Opt".into(),
            generics: vec!["T".into()],
            kind: AdtKind::Enum(vec![
                VariantDef { name: "some".into(), fields: vec![field(t)], named: false },
                VariantDef { name: "none".into(), fields: vec![], named: false },
            ]),
            item: None,
            public: true,
            c_layout: None,
        };
        let res = AdtDef {
            name: "Res".into(),
            generics: vec!["T".into(), "E".into()],
            kind: AdtKind::Enum(vec![
                VariantDef { name: "ok".into(), fields: vec![field(t)], named: false },
                VariantDef { name: "err".into(), fields: vec![field(e)], named: false },
            ]),
            item: None,
            public: true,
            c_layout: None,
        };
        let mut adt_by_name = HashMap::new();
        adt_by_name.insert("Opt".to_string(), AdtId(0));
        adt_by_name.insert("Res".to_string(), AdtId(1));
        TyCtx {
            types,
            common,
            adts: vec![opt, res],
            adt_by_name,
            fns: HashMap::new(),
            consts: HashMap::new(),
            traits: HashMap::new(),
            impls: vec![],
            derives: HashMap::new(),
            aliases: HashMap::new(),
            opt: AdtId(0),
            res: AdtId(1),
        }
    }

    pub fn intern(&mut self, ty: Ty) -> TyId {
        self.types.intern(ty)
    }

    pub fn get(&self, id: TyId) -> &Ty {
        self.types.get(id)
    }

    pub fn show(&self, id: TyId) -> String {
        display(&self.types, &self.adts, id)
    }

    /// The lanes of a SIMD vector type.
    pub fn vector(&self, t: TyId) -> Option<crate::types::Lane> {
        match self.get(t) {
            Ty::Builtin(Builtin::Vec, a) if a.len() == 2 => crate::types::Lane::of(self.get(a[0])),
            _ => None,
        }
    }

    /// The vector type of these lanes.
    pub fn vector_ty(&mut self, lane: crate::types::Lane) -> TyId {
        let l = self.intern(lane.ty());
        let n = self.intern(Ty::Const(lane.count() as u64));
        self.intern(Ty::Builtin(Builtin::Vec, vec![l, n]))
    }

    /// Whether a SIMD vector is part of `t` (a list of vectors, a tuple with one); a vector itself is not.
    pub fn nests_vector(&self, t: TyId) -> bool {
        let has = |x: &TyId| self.vector(*x).is_some() || self.nests_vector(*x);
        match self.get(t) {
            Ty::Builtin(Builtin::Vec, _) => false,
            Ty::Tuple(ts) | Ty::Adt(_, ts) | Ty::Builtin(_, ts) => ts.iter().any(has),
            Ty::Fn { params, ret, .. } => params.iter().any(has) || has(ret),
            _ => false,
        }
    }

    pub fn head(&self, t: TyId) -> Option<Head> {
        Some(match self.get(t) {
            Ty::Adt(id, _) => Head::Adt(*id),
            Ty::Builtin(Builtin::Vec, _) if self.vector(t).is_some() => Head::Vector(self.vector(t).unwrap()),
            Ty::Builtin(b, _) => Head::Builtin(*b),
            Ty::Int(i) => Head::Int(*i),
            Ty::Float(f) => Head::Float(*f),
            Ty::Bool => Head::Bool,
            Ty::Char => Head::Char,
            Ty::Str => Head::Str,
            Ty::Bytes => Head::Bytes,
            Ty::Unit => Head::Unit,
            Ty::Tuple(_) => Head::Tuple,
            Ty::Fn { .. } => Head::Fn,
            _ => return None,
        })
    }

    /// Is `have` equal to `want`, or does it have `want` as a (transitive) supertrait?
    pub fn trait_implies(&self, have: &str, want: &str) -> bool {
        if have == want {
            return true;
        }
        self.traits.get(have).is_some_and(|t| t.supertraits.iter().any(|s| self.trait_implies(s, want)))
    }

    pub fn adt(&self, id: AdtId) -> &AdtDef {
        &self.adts[id.0 as usize]
    }

    pub fn opt_of(&mut self, t: TyId) -> TyId {
        let o = self.opt;
        self.intern(Ty::Adt(o, vec![t]))
    }

    pub fn res_of(&mut self, t: TyId, e: TyId) -> TyId {
        let r = self.res;
        self.intern(Ty::Adt(r, vec![t, e]))
    }

    /// Replace generic parameters by name.
    pub fn subst(&mut self, ty: TyId, map: &HashMap<String, TyId>) -> TyId {
        if map.is_empty() {
            return ty;
        }
        let t = self.get(ty).clone();
        match t {
            Ty::Param(ref n) => map.get(n).copied().unwrap_or(ty),
            Ty::Tuple(ts) => {
                let ts = ts.into_iter().map(|t| self.subst(t, map)).collect();
                self.intern(Ty::Tuple(ts))
            }
            Ty::Adt(a, args) => {
                let args = args.into_iter().map(|t| self.subst(t, map)).collect();
                self.intern(Ty::Adt(a, args))
            }
            Ty::Builtin(b, args) => {
                let args = args.into_iter().map(|t| self.subst(t, map)).collect();
                self.intern(Ty::Builtin(b, args))
            }
            Ty::Fn { params, ret, effects } => {
                let params = params.into_iter().map(|t| self.subst(t, map)).collect();
                let ret = self.subst(ret, map);
                self.intern(Ty::Fn { params, ret, effects })
            }
            _ => ty,
        }
    }
}

impl Default for TyCtx {
    fn default() -> Self {
        Self::new()
    }
}

fn norm_effects(effects: &[ast::Ident]) -> Effects {
    let mut es: Vec<String> = effects.iter().map(|e| e.name.clone()).collect();
    es.sort();
    es.dedup();
    es
}

struct Collector<'a> {
    cx: &'a mut TyCtx,
    diags: &'a mut Vec<Diag>,
    module: &'a ast::Module,
}

/// Build the type context for a module. Call after name resolution.
pub fn collect(module: &ast::Module, diags: &mut Vec<Diag>) -> TyCtx {
    let mut cx = TyCtx::new();
    // Prelude first. It is part of the compiler: its errors are bugs there, reported as such.
    let pfile = crate::source::SourceFile::new("<prelude>", PRELUDE);
    let mut pdiags = vec![];
    let prelude = crate::parser::parse(&pfile, &mut pdiags);
    {
        let mut c = Collector { cx: &mut cx, diags: &mut pdiags, module: &prelude };
        c.declare();
        c.define();
    }
    for d in pdiags.iter().filter(|d| d.severity == crate::diag::Severity::Error) {
        diags.push(crate::stdlib::lib_error("prelude_traits", PRELUDE, d, 0));
    }
    for t in cx.traits.values_mut() {
        t.item = None;
    }
    for a in cx.adts.iter_mut() {
        a.item = None;
    }
    let mut c = Collector { cx: &mut cx, diags, module };
    c.declare();
    c.define();
    c.check_recursive_structs();
    c.check_impls();
    cx
}

/// Lower a syntactic type after collection (used by the type checker).
pub fn lower_type(cx: &mut TyCtx, module: &ast::Module, diags: &mut Vec<Diag>, t: &ast::Type, env: &Env) -> TyId {
    Collector { cx, diags, module }.lower(t, env)
}

/// Lower a function signature after collection (methods, closures in impls).
pub fn lower_sig(cx: &mut TyCtx, module: &ast::Module, diags: &mut Vec<Diag>, f: &ast::FnDecl, env: &Env, public: bool) -> FnSig {
    Collector { cx, diags, module }.fn_sig(f, env, public, false)
}

/// Generic parameter names of a declaration, split into (types, effects).
pub fn env_for(gs: &[ast::GenericParam]) -> Env {
    let mut env = Env::default();
    for g in gs {
        if g.name.name.starts_with(|c: char| c.is_ascii_lowercase()) {
            env.effect_params.push(g.name.name.clone());
        } else {
            env.generics.push(g.name.name.clone());
        }
    }
    env
}

impl<'a> Collector<'a> {
    fn err(&mut self, code: &'static str, span: Span, msg: impl Into<String>) {
        self.diags.push(Diag::error(code, span, msg));
    }

    /// Pass 1: register names so that declarations can refer to each other in any order.
    fn declare(&mut self) {
        for (i, item) in self.module.items.iter().enumerate() {
            let public = item.vis != Vis::Private;
            match &item.kind {
                ItemKind::Struct(s) => self.declare_adt(&s.name.name, &s.generics, AdtKind::Struct(vec![]), i, public),
                ItemKind::Enum(e) => self.declare_adt(&e.name.name, &e.generics, AdtKind::Enum(vec![]), i, public),
                ItemKind::Trait(t) => {
                    let def = TraitDef {
                        name: t.name.name.clone(),
                        generics: t.generics.iter().map(|g| g.name.name.clone()).collect(),
                        supertraits: vec![],
                        item: Some(i as u32),
                        methods: vec![],
                    };
                    self.cx.traits.insert(t.name.name.clone(), def);
                }
                ItemKind::TypeAlias(a) => {
                    let def = AliasDef { generics: a.generics.iter().map(|g| g.name.name.clone()).collect(), item: i as u32, ty: None, lowering: false };
                    self.cx.aliases.insert(a.name.name.clone(), def);
                }
                _ => {}
            }
        }
    }

    fn declare_adt(&mut self, name: &str, generics: &[ast::GenericParam], kind: AdtKind, item: usize, public: bool) {
        let id = AdtId(self.cx.adts.len() as u32);
        self.cx.adts.push(AdtDef {
            name: name.to_string(),
            generics: generics.iter().map(|g| g.name.name.clone()).collect(),
            kind,
            item: Some(item as u32),
            public,
            c_layout: None,
        });
        self.cx.adt_by_name.insert(name.to_string(), id);
    }

    /// Fields of a `@layout(c)` struct must have a C representation.
    fn check_c_fields(&mut self, s: &ast::StructDecl, fields: &[FieldDef]) {
        if !s.generics.is_empty() {
            self.err("E0307", s.name.span, format!("`@layout(c)` struct `{}` cannot be generic", s.name.name));
        }
        for (f, d) in s.fields.iter().zip(fields) {
            if self.cx.scalar_size(d.ty).is_none() {
                let shown = self.cx.show(d.ty);
                self.err("E0307", f.ty.span, format!("field `{}` of `@layout(c)` struct `{}` has type `{shown}`; C layout needs numbers, `Bool`, `Char` or `Ptr`", f.name.name, s.name.name));
            }
        }
    }

    /// Pass 2: lower every signature and layout.
    fn define(&mut self) {
        let module = self.module;
        for (idx, item) in module.items.iter().enumerate() {
            let public = item.vis != Vis::Private;
            if matches!(item.kind, ItemKind::Struct(_) | ItemKind::Enum(_)) {
                self.derives(item);
            }
            match &item.kind {
                ItemKind::Struct(s) => {
                    let env = self.env_for(&s.generics);
                    let fields = self.fields(&s.fields, &env);
                    let id = self.cx.adt_by_name[&s.name.name];
                    let c = c_layout_attr(item);
                    if c.is_some() {
                        self.check_c_fields(s, &fields);
                    }
                    let def = &mut self.cx.adts[id.0 as usize];
                    def.kind = AdtKind::Struct(fields);
                    def.c_layout = c;
                }
                ItemKind::Enum(e) => {
                    let env = self.env_for(&e.generics);
                    let mut variants = vec![];
                    for v in &e.variants {
                        let (fields, named) = match &v.kind {
                            ast::VariantKind::Unit => (vec![], false),
                            ast::VariantKind::Tuple(tys) => (
                                tys.iter().map(|t| FieldDef { name: String::new(), ty: self.inner(t, &env), public: true }).collect(),
                                false,
                            ),
                            ast::VariantKind::Struct(fs) => (self.fields(fs, &env), true),
                        };
                        variants.push(VariantDef { name: v.name.name.clone(), fields, named });
                    }
                    let id = self.cx.adt_by_name[&e.name.name];
                    self.cx.adts[id.0 as usize].kind = AdtKind::Enum(variants);
                }
                ItemKind::Trait(t) => {
                    let mut supers = vec![];
                    for s in &t.supertraits {
                        if let Some(n) = self.trait_ref(s) {
                            supers.push(n);
                        }
                    }
                    let mut env = self.env_for(&t.generics);
                    env.self_ty = Some(self.cx.intern(Ty::Param("Self".into())));
                    let mut methods = vec![];
                    for it in &t.items {
                        if let ItemKind::Fn(f) = &it.kind {
                            let sig = self.fn_sig(f, &env, true, false);
                            methods.push(TraitMethod { sig, has_default: f.body.is_some() });
                        }
                    }
                    let def = self.cx.traits.get_mut(&t.name.name).unwrap();
                    def.supertraits = supers;
                    def.methods = methods;
                }
                ItemKind::Impl(im) => self.impl_decl(im, idx as u32, item.span),
                ItemKind::TypeAlias(a) => {
                    self.alias(&a.name.name, a.name.span);
                }
                ItemKind::Fn(f) => {
                    let sig = self.fn_sig(f, &Env::default(), public, false);
                    self.cx.fns.insert(f.name.name.clone(), sig);
                }
                ItemKind::Extern(ext) => {
                    if ext.abi != "c" {
                        self.err("E0305", item.span, format!("unsupported ABI \"{}\"; only \"c\" is supported", ext.abi));
                    }
                    for it in &ext.items {
                        if let ItemKind::Fn(f) = &it.kind {
                            let mut sig = self.fn_sig(f, &Env::default(), it.vis != Vis::Private, true);
                            for e in ["ffi", "unsafe"] {
                                if !sig.effects.iter().any(|x| x == e) {
                                    sig.effects.push(e.into());
                                }
                            }
                            sig.effects.sort();
                            self.cx.fns.insert(f.name.name.clone(), sig);
                        }
                    }
                }
                ItemKind::Const(c) => {
                    let ty = c.ty.as_ref().map(|t| self.lower(t, &Env::default()));
                    self.cx.consts.insert(c.name.name.clone(), ty);
                }
                ItemKind::Use(_) | ItemKind::Test(_) => {}
            }
        }
    }

    fn derives(&mut self, item: &ast::Item) {
        let name = match &item.kind {
            ItemKind::Struct(s) => &s.name.name,
            ItemKind::Enum(e) => &e.name.name,
            _ => return,
        };
        let id = self.cx.adt_by_name[name];
        for a in item.attrs.iter().filter(|a| a.name.name == "derive") {
            for arg in &a.args {
                let ast::ExprKind::Ident(t) = &arg.kind else {
                    self.err("E0427", arg.span, "`@derive` takes trait names");
                    continue;
                };
                if !DERIVABLE.contains(&t.as_str()) {
                    self.diags.push(
                        Diag::error("E0427", arg.span, format!("`{t}` cannot be derived"))
                            .note(format!("derivable traits: {}; implement others with `impl {t} for {name} {{ ... }}`", DERIVABLE.join(", "))),
                    );
                    continue;
                }
                let list = self.cx.derives.entry(id).or_default();
                if list.contains(t) {
                    self.err("E0424", arg.span, format!("`{t}` is derived twice"));
                } else {
                    list.push(t.clone());
                }
            }
        }
    }

    fn impl_decl(&mut self, im: &ast::ImplDecl, item: u32, span: Span) {
        let mut env = self.env_for(&im.generics);
        let target = self.lower(&im.target, &env);
        env.self_ty = Some(target);
        let generics = im
            .generics
            .iter()
            .filter(|g| !g.name.name.starts_with(|c: char| c.is_ascii_lowercase()))
            .map(|g| GenericSig { name: g.name.name.clone(), bounds: g.bounds.iter().filter_map(|b| self.trait_ref(b)).collect() })
            .collect();
        let (trait_, trait_args) = match &im.trait_ {
            Some(t) => {
                let name = self.trait_ref(t);
                let args = match &t.kind {
                    TypeKind::Path { args, .. } => args
                        .iter()
                        .map(|a| match a {
                            TypeArg::Type(t) => self.lower(t, &env),
                            TypeArg::Const(_) => self.cx.common.error,
                        })
                        .collect(),
                    _ => vec![],
                };
                (name, args)
            }
            None => (None, vec![]),
        };
        if im.trait_.is_some() && trait_.is_none() {
            return; // bad trait reference, already reported
        }
        let mut methods = vec![];
        for it in &im.items {
            if let ItemKind::Fn(f) = &it.kind {
                methods.push(self.fn_sig(f, &env, it.vis != Vis::Private || trait_.is_some(), false));
            }
        }
        self.cx.impls.push(ImplDef { generics, trait_, trait_args, target, methods, item, span });
    }

    /// Coherence (orphan rule, duplicates) and trait conformance of every impl.
    fn check_impls(&mut self) {
        let impls = self.cx.impls.clone();
        let mut seen_trait: Vec<(String, Head)> = vec![];
        let mut seen_inherent: HashMap<Head, Vec<String>> = HashMap::new();
        for im in &impls {
            let ItemKind::Impl(ast_impl) = &self.module.items[im.item as usize].kind else { continue };
            let target_span = ast_impl.target.span;
            let Some(head) = self.cx.head(im.target) else {
                if !matches!(self.cx.get(im.target), Ty::Error) {
                    self.err("E0423", target_span, "impls must target a concrete type, not a generic parameter");
                }
                continue;
            };
            // The standard library extends the built-in types.
            let from_std = self.module.items[im.item as usize].from_std();
            let local_type = from_std || matches!(head, Head::Adt(id) if self.cx.adt(id).item.is_some());
            let fns: Vec<&ast::FnDecl> = ast_impl
                .items
                .iter()
                .filter_map(|i| match &i.kind {
                    ItemKind::Fn(f) => Some(f),
                    _ => None,
                })
                .collect();
            match &im.trait_ {
                None => {
                    if !local_type {
                        let t = self.cx.show(im.target);
                        self.diags.push(
                            Diag::error("E0423", target_span, format!("cannot add methods to `{t}`: it is not defined in this module"))
                                .note("define a trait and implement it, or wrap the type in a struct"),
                        );
                        continue;
                    }
                    let names = seen_inherent.entry(head).or_default();
                    let mut dups = vec![];
                    for (m, f) in im.methods.iter().zip(&fns) {
                        if names.contains(&m.name) {
                            dups.push((f.name.span, m.name.clone()));
                        } else {
                            names.push(m.name.clone());
                        }
                    }
                    for (sp, n) in dups {
                        self.err("E0201", sp, format!("method `{n}` is already defined for this type"));
                    }
                }
                Some(tname) => {
                    let local_trait = self.cx.traits.get(tname).is_some_and(|t| t.item.is_some());
                    if !local_type && !local_trait {
                        let t = self.cx.show(im.target);
                        self.diags.push(
                            Diag::error("E0423", target_span, format!("cannot implement `{tname}` for `{t}`: neither is defined in this module"))
                                .note("orphan rule: an impl lives with its trait or its type, so two packages can never conflict"),
                        );
                        continue;
                    }
                    let derived = matches!(head, Head::Adt(id) if self.cx.derives.get(&id).is_some_and(|d| d.contains(tname)));
                    if derived || seen_trait.iter().any(|(n, h)| n == tname && *h == head) {
                        let t = self.cx.show(im.target);
                        self.err("E0424", target_span, format!("`{tname}` is implemented more than once for `{t}`"));
                        continue;
                    }
                    seen_trait.push((tname.clone(), head));
                    self.check_conformance(im, ast_impl, &fns, tname);
                }
            }
        }
    }

    fn check_conformance(&mut self, im: &ImplDef, ast_impl: &ast::ImplDecl, fns: &[&ast::FnDecl], tname: &str) {
        let tdef = self.cx.traits[tname].clone();
        if im.trait_args.len() != tdef.generics.len() {
            self.err("E0300", ast_impl.trait_.as_ref().unwrap().span, format!("trait `{tname}` takes {} generic argument(s)", tdef.generics.len()));
            return;
        }
        let mut map: HashMap<String, TyId> = tdef.generics.iter().cloned().zip(im.trait_args.iter().copied()).collect();
        map.insert("Self".into(), im.target);
        for (sig, f) in im.methods.iter().zip(fns) {
            let Some(tm) = tdef.method(&sig.name).cloned() else {
                let mut d = Diag::error("E0421", f.name.span, format!("`{}` is not a method of trait `{tname}`", sig.name));
                if let Some(s) = crate::resolve::suggest(&sig.name, tdef.methods.iter().map(|m| m.sig.name.as_str())) {
                    d = d.guess(f.name.span, s.to_string());
                }
                self.diags.push(d);
                continue;
            };
            let want_params: Vec<TyId> = tm.sig.params.iter().map(|p| self.cx.subst(p.ty, &map)).collect();
            let want_ret = self.cx.subst(tm.sig.ret, &map);
            let modes_ok = tm.sig.self_mode == sig.self_mode && tm.sig.params.iter().zip(&sig.params).all(|(a, b)| a.mode == b.mode);
            let types_ok = want_params.len() == sig.params.len() && want_params.iter().zip(&sig.params).all(|(a, b)| *a == b.ty) && want_ret == sig.ret;
            if !modes_ok || !types_ok || tm.sig.generics.len() != sig.generics.len() {
                let want = self.sig_text(&tm.sig, &map);
                self.diags.push(Diag::error("E0422", f.name.span, format!("method `{}` does not match trait `{tname}`; expected `{want}`", sig.name)));
            }
        }
        let missing: Vec<TraitMethod> =
            tdef.methods.iter().filter(|m| !m.has_default && !im.methods.iter().any(|s| s.name == m.sig.name)).cloned().collect();
        if !missing.is_empty() {
            let names: Vec<String> = missing.iter().map(|m| format!("`{}`", m.sig.name)).collect();
            let mut stubs = String::new();
            for m in &missing {
                stubs.push_str(&format!("    {} {{\n        todo()\n    }}\n", self.sig_text(&m.sig, &map)));
            }
            let close = self.module.items[im.item as usize].span.hi - 1;
            self.diags.push(
                Diag::error(
                    "E0420",
                    ast_impl.target.span,
                    format!("missing method{} {} of trait `{tname}`", if missing.len() == 1 { "" } else { "s" }, names.join(", ")),
                )
                .fix(Span::new(close, close), stubs),
            );
        }
    }

    /// Render a method signature as Siqod source (diagnostics and stub fixes).
    fn sig_text(&mut self, sig: &FnSig, map: &HashMap<String, TyId>) -> String {
        let mode = |m: ParamMode| match m {
            ParamMode::Mut => "mut ",
            ParamMode::Own => "own ",
            ParamMode::Borrow => "",
        };
        let mut parts = vec![];
        if let Some(m) = sig.self_mode {
            parts.push(format!("{}self", mode(m)));
        }
        for p in &sig.params {
            let t = self.cx.subst(p.ty, map);
            parts.push(format!("{}{}: {}", mode(p.mode), p.name, self.cx.show(t)));
        }
        let ret = self.cx.subst(sig.ret, map);
        let mut s = format!("fn {}({})", sig.name, parts.join(", "));
        if ret != self.cx.common.unit {
            s.push_str(&format!(" -> {}", self.cx.show(ret)));
        }
        for e in &sig.effects {
            s.push_str(&format!(" !{e}"));
        }
        s
    }


    fn env_for(&mut self, gs: &[ast::GenericParam]) -> Env {
        env_for(gs)
    }

    fn fields(&mut self, fs: &[ast::Field], env: &Env) -> Vec<FieldDef> {
        fs.iter().map(|f| FieldDef { name: f.name.name.clone(), ty: self.inner(&f.ty, env), public: f.vis != Vis::Private }).collect()
    }

    /// A type that is part of another one (an argument, a tuple part, a field): never a SIMD vector,
    /// which lives in a register.
    fn inner(&mut self, t: &ast::Type, env: &Env) -> TyId {
        let ty = self.lower(t, env);
        if self.cx.vector(ty).is_some() {
            self.diags.push(
                Diag::error("E0456", t.span, format!("`{}` is a SIMD vector and cannot be part of another type", self.cx.show(ty)))
                    .note("vectors live in registers: keep them in locals and parameters, and take their lanes with `v.to_list()`"),
            );
        }
        ty
    }

    pub fn fn_sig(&mut self, f: &ast::FnDecl, outer: &Env, public: bool, is_extern: bool) -> FnSig {
        let mut env = outer.clone();
        let own = self.env_for(&f.generics);
        env.generics.extend(own.generics.iter().cloned());
        env.effect_params.extend(own.effect_params.iter().cloned());
        let mut generics = vec![];
        for g in &f.generics {
            if g.name.name.starts_with(|c: char| c.is_ascii_lowercase()) {
                if !g.bounds.is_empty() {
                    self.err("E0304", g.name.span, "effect parameters cannot have trait bounds");
                }
                continue;
            }
            let bounds = g.bounds.iter().filter_map(|b| self.trait_ref(b)).collect();
            generics.push(GenericSig { name: g.name.name.clone(), bounds });
        }
        let mut params = vec![];
        let mut self_mode = None;
        for p in &f.params {
            match &p.ty {
                None => self_mode = Some(p.mode),
                Some(t) => params.push(ParamSig { name: p.name.name.clone(), mode: p.mode, ty: self.lower(t, &env) }),
            }
        }
        let ret = match &f.ret {
            Some(t) => self.lower(t, &env),
            None => self.cx.common.unit,
        };
        FnSig {
            name: f.name.name.clone(),
            generics,
            effect_params: own.effect_params,
            self_mode,
            params,
            ret,
            effects: norm_effects(&f.effects),
            public,
            is_extern,
            variadic: f.variadic,
            span: f.name.span,
        }
    }

    /// A type used as a trait bound / supertrait: returns the trait name.
    fn trait_ref(&mut self, t: &ast::Type) -> Option<String> {
        match &t.kind {
            TypeKind::Path { path, .. } if path.len() == 1 => {
                let n = &path[0].name;
                if self.cx.traits.contains_key(n) {
                    Some(n.clone())
                } else {
                    self.err("E0304", t.span, format!("`{n}` is not a trait; bounds must be traits"));
                    None
                }
            }
            TypeKind::Path { .. } => None, // trait from another module: checked once modules exist
            _ => {
                self.err("E0304", t.span, "bounds must be trait names");
                None
            }
        }
    }

    fn alias(&mut self, name: &str, span: Span) -> Option<TyId> {
        let def = self.cx.aliases.get_mut(name)?;
        if let Some(t) = def.ty {
            return Some(t);
        }
        if def.lowering {
            self.err("E0306", span, format!("type alias `{name}` refers to itself; use a struct or enum for recursive types"));
            return Some(self.cx.common.error);
        }
        def.lowering = true;
        let item = def.item;
        let generics = def.generics.clone();
        let ItemKind::TypeAlias(a) = &self.module.items[item as usize].kind else { unreachable!() };
        let env = Env { generics, ..Env::default() };
        let ty = self.lower(&a.ty, &env);
        let def = self.cx.aliases.get_mut(name).unwrap();
        def.ty = Some(ty);
        def.lowering = false;
        Some(ty)
    }

    fn arity_err(&mut self, span: Span, name: &str, want: usize, got: usize) {
        self.err("E0300", span, format!("`{name}` takes {want} generic argument{}, found {got}", if want == 1 { "" } else { "s" }));
    }

    fn lower_args(&mut self, args: &[TypeArg], env: &Env, const_at: Option<usize>, name: &str, span: Span) -> Vec<TyId> {
        let mut out = vec![];
        for (i, a) in args.iter().enumerate() {
            match (a, Some(i) == const_at) {
                (TypeArg::Type(t), false) => out.push(self.inner(t, env)),
                (TypeArg::Const(e), true) => match &e.kind {
                    ast::ExprKind::Int(v) if *v <= u64::MAX as u128 => out.push(self.cx.intern(Ty::Const(*v as u64))),
                    _ => {
                        self.err("E0303", e.span, "const generic arguments must be integer literals");
                        out.push(self.cx.common.error);
                    }
                },
                (TypeArg::Type(t), true) => {
                    self.err("E0303", t.span, format!("argument {} of `{name}` must be an integer constant, e.g. `{name}[U8, 16]`", i + 1));
                    out.push(self.cx.common.error);
                }
                (TypeArg::Const(e), false) => {
                    self.err("E0303", e.span, format!("argument {} of `{name}` must be a type", i + 1));
                    out.push(self.cx.common.error);
                }
            }
        }
        let _ = span;
        out
    }

    pub fn lower(&mut self, t: &ast::Type, env: &Env) -> TyId {
        match &t.kind {
            TypeKind::Unit => self.cx.common.unit,
            TypeKind::Error => self.cx.common.error,
            TypeKind::Tuple(ts) => {
                let ts = ts.iter().map(|t| self.inner(t, env)).collect();
                self.cx.intern(Ty::Tuple(ts))
            }
            TypeKind::Fn { params, ret, effects } => {
                let params = params.iter().map(|t| self.inner(t, env)).collect();
                let ret = self.inner(ret, env);
                self.cx.intern(Ty::Fn { params, ret, effects: norm_effects(effects) })
            }
            TypeKind::SelfType => env.self_ty.unwrap_or_else(|| self.cx.intern(Ty::Param("Self".into()))),
            TypeKind::Dyn(inner) => match self.trait_ref(inner) {
                Some(n) => self.cx.intern(Ty::Dyn(n)),
                None => self.cx.common.error,
            },
            TypeKind::Path { path, args } => {
                // `module.Type`: standard-library items carry their qualified name.
                let joined;
                let name = if path.len() > 1 {
                    let first = crate::stdlib::module_of(self.module, &path[0].name).unwrap_or_else(|| path[0].name.clone());
                    joined = std::iter::once(first.as_str()).chain(path[1..].iter().map(|p| p.name.as_str())).collect::<Vec<_>>().join(".");
                    if !self.cx.adt_by_name.contains_key(&joined) && !self.cx.aliases.contains_key(&joined) {
                        // Another module: resolved once multi-module builds exist.
                        return self.cx.common.error;
                    }
                    joined.as_str()
                } else {
                    path[0].name.as_str()
                };
                let span = t.span;
                let prim = match name {
                    "Int" | "I64" => Some(Ty::Int(IntTy::I64)),
                    "I8" => Some(Ty::Int(IntTy::I8)),
                    "I16" => Some(Ty::Int(IntTy::I16)),
                    "I32" => Some(Ty::Int(IntTy::I32)),
                    "U8" => Some(Ty::Int(IntTy::U8)),
                    "U16" => Some(Ty::Int(IntTy::U16)),
                    "U32" => Some(Ty::Int(IntTy::U32)),
                    "U64" => Some(Ty::Int(IntTy::U64)),
                    "Float" | "F64" => Some(Ty::Float(FloatTy::F64)),
                    "F32" => Some(Ty::Float(FloatTy::F32)),
                    "Bool" => Some(Ty::Bool),
                    "Char" => Some(Ty::Char),
                    "Str" => Some(Ty::Str),
                    "Bytes" => Some(Ty::Bytes),
                    "Never" => Some(Ty::Never),
                    _ => None,
                };
                if let Some(p) = prim {
                    if !args.is_empty() {
                        self.arity_err(span, name, 0, args.len());
                    }
                    return self.cx.intern(p);
                }
                if let Some(&(_, lane, _)) = crate::types::VECTORS.iter().find(|v| v.0 == name) {
                    if !args.is_empty() {
                        self.arity_err(span, name, 0, args.len());
                    }
                    return self.cx.vector_ty(lane);
                }
                if env.generics.iter().any(|g| g == name) {
                    if !args.is_empty() {
                        self.err("E0300", span, format!("generic parameter `{name}` cannot take arguments"));
                    }
                    return self.cx.intern(Ty::Param(name.to_string()));
                }
                if let Some(&(_, b, arity)) = Builtin::ALL.iter().find(|(n, b, _)| *n == name && *b != Builtin::Vec) {
                    if args.len() != arity {
                        self.arity_err(span, name, arity, args.len());
                        return self.cx.common.error;
                    }
                    let args = self.lower_args(args, env, b.const_arg(), name, span);
                    return self.cx.intern(Ty::Builtin(b, args));
                }
                if let Some(&id) = self.cx.adt_by_name.get(name) {
                    let arity = self.cx.adts[id.0 as usize].generics.len();
                    if args.len() != arity {
                        self.arity_err(span, name, arity, args.len());
                        return self.cx.common.error;
                    }
                    let args = self.lower_args(args, env, None, name, span);
                    return self.cx.intern(Ty::Adt(id, args));
                }
                if self.cx.aliases.contains_key(name) {
                    let generics = self.cx.aliases[name].generics.clone();
                    if args.len() != generics.len() {
                        self.arity_err(span, name, generics.len(), args.len());
                        return self.cx.common.error;
                    }
                    let lowered = self.lower_args(args, env, None, name, span);
                    let target = self.alias(name, span).unwrap();
                    let map: HashMap<String, TyId> = generics.into_iter().zip(lowered).collect();
                    return self.cx.subst(target, &map);
                }
                if self.cx.traits.contains_key(name) {
                    self.diags.push(
                        Diag::error("E0301", span, format!("trait `{name}` used as a type"))
                            .fix(span, format!("dyn {name}"))
                            .note(format!("use a generic `[T: {name}]` for static dispatch, or `dyn {name}` for dynamic dispatch")),
                    );
                    return self.cx.common.error;
                }
                // Unknown names were already reported by the resolver.
                self.cx.common.error
            }
        }
    }

    /// A struct that contains itself by value (directly, or through other structs,
    /// tuples or arrays) has infinite size. Recursion through an enum (incl. `Opt`),
    /// `List`, `Ref` etc. is fine: enums are boxed automatically when recursive.
    fn check_recursive_structs(&mut self) {
        let n = self.cx.adts.len();
        let mut reported = HashSet::new();
        for start in 0..n {
            if !matches!(self.cx.adts[start].kind, AdtKind::Struct(_)) {
                continue;
            }
            let mut stack = vec![(start, vec![start])];
            let mut seen = HashSet::new();
            while let Some((cur, path)) = stack.pop() {
                let AdtKind::Struct(fields) = &self.cx.adts[cur].kind else { continue };
                for f in fields {
                    let mut inner = vec![];
                    self.inline_structs(f.ty, &mut inner);
                    for s in inner {
                        if s == start {
                            if reported.insert(start) {
                                let names: Vec<String> = path.iter().chain(std::iter::once(&start)).map(|&i| self.cx.adts[i].name.clone()).collect();
                                let item = self.cx.adts[start].item.unwrap() as usize;
                                let span = match &self.module.items[item].kind {
                                    ItemKind::Struct(s) => s.name.span,
                                    _ => self.module.items[item].span,
                                };
                                self.diags.push(
                                    Diag::error("E0302", span, format!("struct `{}` contains itself and would have infinite size: {}", names[0], names.join(" -> ")))
                                        .note("put the recursive field behind `Opt[...]`, `List[...]` or `Ref[...]`"),
                                );
                            }
                        } else if seen.insert(s) {
                            let mut p = path.clone();
                            p.push(s);
                            stack.push((s, p));
                        }
                    }
                }
            }
        }
    }

    /// Structs stored inline (by value, without indirection) in `ty`.
    fn inline_structs(&self, ty: TyId, out: &mut Vec<usize>) {
        match self.cx.get(ty) {
            Ty::Adt(id, _) if matches!(self.cx.adts[id.0 as usize].kind, AdtKind::Struct(_)) => out.push(id.0 as usize),
            Ty::Tuple(ts) => ts.iter().for_each(|&t| self.inline_structs(t, out)),
            Ty::Builtin(Builtin::Array, args) => self.inline_structs(args[0], out),
            _ => {}
        }
    }
}

/// One line describing a signature, in the format `selfhost` reproduces.
pub fn sig_line(cx: &TyCtx, sig: &FnSig) -> String {
    let mode = |m: ParamMode| match m {
        ParamMode::Mut => "mut ",
        ParamMode::Own => "own ",
        ParamMode::Borrow => "",
    };
    let generics: Vec<String> = sig.generics.iter().map(|g| if g.bounds.is_empty() { g.name.clone() } else { format!("{}:{}", g.name, g.bounds.join("+")) }).collect();
    let mut params: Vec<String> = vec![];
    if let Some(m) = sig.self_mode {
        params.push(format!("{}self", mode(m)));
    }
    for p in &sig.params {
        params.push(format!("{}{}:{}", mode(p.mode), p.name, cx.show(p.ty)));
    }
    if sig.variadic {
        params.push("...".into());
    }
    format!(
        "{}[{}][{}]({}) -> {} !{} {} {}",
        sig.name,
        generics.join(","),
        sig.effect_params.join(","),
        params.join(", "),
        cx.show(sig.ret),
        sig.effects.join("!"),
        if sig.public { "pub" } else { "priv" },
        if sig.is_extern { "extern" } else { "native" }
    )
}

/// Resolve and collect the single file `text` with the library it uses, and describe what the
/// file declares: adts, functions, traits, impls, constants, derives and the findings of
/// collection. `None` when it has syntax errors.
pub fn dump(text: &str) -> Option<String> {
    let file = crate::source::SourceFile::new("t.sq", text);
    let mut diags = vec![];
    let mut module = crate::parser::parse(&file, &mut diags);
    if crate::diag::has_errors(&diags) {
        return None;
    }
    let user_items = module.items.len();
    crate::stdlib::link(&file, &mut module, &mut diags);
    let mut found = vec![];
    let _res = crate::resolve::resolve(&module, &mut found);
    let mut found = vec![];
    let cx = collect(&module, &mut found);
    let user = text.len() as u32;
    let mut out = String::new();
    for (i, item) in module.items.iter().enumerate().take(user_items) {
        match &item.kind {
            ItemKind::Struct(_) | ItemKind::Enum(_) => {
                let name = match &item.kind {
                    ItemKind::Struct(s) => &s.name.name,
                    ItemKind::Enum(e) => &e.name.name,
                    _ => unreachable!(),
                };
                let id = cx.adt_by_name[name];
                let def = cx.adt(id);
                let kind = if matches!(def.kind, AdtKind::Struct(_)) { "struct" } else { "enum" };
                out.push_str(&format!("A {} {kind} [{}] {} {:?}\n", def.name, def.generics.join(","), if def.public { "pub" } else { "priv" }, def.c_layout));
                match &def.kind {
                    AdtKind::Struct(fs) => {
                        for f in fs {
                            out.push_str(&format!("  f {} {} {}\n", f.name, cx.show(f.ty), if f.public { "pub" } else { "priv" }));
                        }
                    }
                    AdtKind::Enum(vs) => {
                        for v in vs {
                            out.push_str(&format!("  v {} {}\n", v.name, if v.named { "named" } else { "tuple" }));
                            for f in &v.fields {
                                out.push_str(&format!("    f {} {}\n", f.name, cx.show(f.ty)));
                            }
                        }
                    }
                }
                if let Some(d) = cx.derives.get(&id) {
                    out.push_str(&format!("  derive {}\n", d.join(",")));
                }
            }
            ItemKind::Fn(f) => {
                if let Some(sig) = cx.fns.get(&f.name.name) {
                    out.push_str(&format!("F {}\n", sig_line(&cx, sig)));
                }
            }
            ItemKind::Extern(e) => {
                for it in &e.items {
                    if let ItemKind::Fn(f) = &it.kind
                        && let Some(sig) = cx.fns.get(&f.name.name)
                    {
                        out.push_str(&format!("F {}\n", sig_line(&cx, sig)));
                    }
                }
            }
            ItemKind::Trait(t) => {
                let def = &cx.traits[&t.name.name];
                out.push_str(&format!("T {} [{}] : {}\n", def.name, def.generics.join(","), def.supertraits.join("+")));
                for m in &def.methods {
                    out.push_str(&format!("  m {} {}\n", sig_line(&cx, &m.sig), if m.has_default { "default" } else { "required" }));
                }
            }
            ItemKind::Impl(_) => {
                if let Some(im) = cx.impls.iter().find(|im| im.item as usize == i) {
                    let args: Vec<String> = im.trait_args.iter().map(|a| cx.show(*a)).collect();
                    let gs: Vec<String> = im.generics.iter().map(|g| if g.bounds.is_empty() { g.name.clone() } else { format!("{}:{}", g.name, g.bounds.join("+")) }).collect();
                    out.push_str(&format!("I {}[{}] for {} [{}]\n", im.trait_.clone().unwrap_or("-".into()), args.join(","), cx.show(im.target), gs.join(",")));
                    for m in &im.methods {
                        out.push_str(&format!("  m {}\n", sig_line(&cx, m)));
                    }
                }
            }
            ItemKind::Const(c) => {
                let ty = cx.consts.get(&c.name.name).copied().flatten();
                out.push_str(&format!("C {} {}\n", c.name.name, ty.map_or("-".to_string(), |t| cx.show(t))));
            }
            ItemKind::Use(_) | ItemKind::TypeAlias(_) | ItemKind::Test(_) => {}
        }
    }
    for d in found.iter().filter(|d| d.span.lo < user) {
        out.push_str(&format!("X {} {} {}\n", d.code, d.span.lo, d.span.hi));
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::source::SourceFile;

    fn build(src: &str) -> (TyCtx, Vec<&'static str>) {
        let f = SourceFile::new("t.sq", src);
        let mut d = vec![];
        let m = crate::parser::parse(&f, &mut d);
        crate::resolve::resolve(&m, &mut d);
        assert!(d.is_empty(), "{}", crate::diag::render_human(&d, &f));
        let cx = collect(&m, &mut d);
        (cx, d.iter().map(|d| d.code).collect())
    }

    #[test]
    fn signatures_and_layouts() {
        let (cx, d) = build(
            "struct P[T] { x: T, y: List[T] }\nenum Shape { Circle(Float), Rect { w: Float, h: Float }, Empty }\npub fn f(p: P[Int], mut s: Shape) -> Res[Opt[Int], Str] !net !fs {\n    todo()\n}\n",
        );
        assert!(d.is_empty(), "{d:?}");
        let f = &cx.fns["f"];
        assert_eq!(cx.show(f.params[0].ty), "P[Int]");
        assert_eq!(f.params[1].mode, ParamMode::Mut);
        assert_eq!(cx.show(f.ret), "Res[Opt[Int], Str]");
        assert_eq!(f.effects, vec!["fs", "net"]);
        let shape = cx.adt(cx.adt_by_name["Shape"]);
        let (i, v) = shape.variant("Rect").unwrap();
        assert_eq!((i, v.fields.len(), v.named), (1, 2, true));
    }

    #[test]
    fn interning_dedups() {
        let mut cx = TyCtx::new();
        let a = cx.opt_of(cx.common.int);
        let b = cx.opt_of(cx.common.int);
        assert_eq!(a, b);
    }

    #[test]
    fn arity_errors() {
        let (_, d) = build("fn f(a: List[Int, Int], b: Opt) {\n}\n");
        assert_eq!(d, vec!["E0300", "E0300"]);
    }

    #[test]
    fn array_const_arg() {
        let (cx, d) = build("fn f(a: Array[U8, 16]) {\n}\nfn g(a: Array[U8, U8]) {\n}\n");
        assert_eq!(d, vec!["E0303"]);
        assert_eq!(cx.show(cx.fns["f"].params[0].ty), "Array[U8, 16]");
    }

    #[test]
    fn aliases_substitute() {
        let (cx, d) = build("type Pair[T] = (T, T)\ntype IntPair = Pair[Int]\nfn f(p: IntPair) {\n}\n");
        assert!(d.is_empty(), "{d:?}");
        assert_eq!(cx.show(cx.fns["f"].params[0].ty), "(Int, Int)");
    }

    #[test]
    fn alias_cycle() {
        let (_, d) = build("type A = B\ntype B = A\n");
        assert!(d.contains(&"E0306"));
    }

    #[test]
    fn recursive_struct() {
        let (_, d) = build("struct A { b: B }\nstruct B { a: A }\nstruct Ok1 { next: Opt[Ok1] }\nenum Tree { Leaf, Node(Tree, Tree) }\n");
        assert_eq!(d, vec!["E0302", "E0302"]);
    }

    #[test]
    fn trait_as_type() {
        let (_, d) = build("trait Area {\n    fn area(self) -> Float\n}\nfn f(a: Area, b: dyn Area) {\n}\nfn g[T: Area + Eq](x: T) {\n}\nfn h[T: Int](x: T) {\n}\n");
        assert_eq!(d, vec!["E0301", "E0304"]);
    }

    #[test]
    fn extern_effects() {
        let (cx, _) = build("extern \"c\" {\n    fn puts(s: Ptr[U8]) -> I32\n}\n");
        assert_eq!(cx.fns["puts"].effects, vec!["ffi", "unsafe"]);
    }
}
