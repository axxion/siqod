//! Abstract syntax tree.

use crate::source::Span;

#[derive(Clone, Debug, PartialEq)]
pub struct Ident {
    pub name: String,
    pub span: Span,
}

#[derive(Debug)]
pub struct Module {
    pub items: Vec<Item>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Vis {
    Private,
    Pub,
    PubPkg,
}

#[derive(Debug)]
pub struct Attr {
    pub name: Ident,
    pub args: Vec<Expr>,
    pub span: Span,
}

#[derive(Debug)]
pub struct Item {
    pub doc: Option<String>,
    pub attrs: Vec<Attr>,
    pub vis: Vis,
    pub kind: ItemKind,
    pub span: Span,
    /// Standard-library module the item comes from (`None` for user code).
    pub origin: Option<String>,
}

impl Item {
    /// Whether the item belongs to the standard library (its module id has no dot).
    pub fn from_std(&self) -> bool {
        self.origin.as_deref().is_some_and(|o| !o.contains('.'))
    }

    pub fn has_attr(&self, name: &str) -> bool {
        self.attrs.iter().any(|a| a.name.name == name)
    }
}

#[derive(Debug)]
pub enum ItemKind {
    Use(UseDecl),
    Fn(FnDecl),
    Struct(StructDecl),
    Enum(EnumDecl),
    Trait(TraitDecl),
    Impl(ImplDecl),
    Const(ConstDecl),
    TypeAlias(TypeAlias),
    Test(TestDecl),
    Extern(ExternBlock),
}

#[derive(Debug)]
pub struct UseDecl {
    pub path: Vec<Ident>,
    pub alias: Option<Ident>,
}

#[derive(Debug)]
pub struct GenericParam {
    pub name: Ident,
    pub bounds: Vec<Type>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParamMode {
    Borrow,
    Mut,
    Own,
}

#[derive(Debug)]
pub struct Param {
    pub mode: ParamMode,
    pub name: Ident,
    /// `None` only for `self`.
    pub ty: Option<Type>,
    pub span: Span,
}

#[derive(Debug)]
pub struct Ensures {
    pub binding: Option<Ident>,
    pub cond: Expr,
}

#[derive(Debug)]
pub struct FnDecl {
    pub name: Ident,
    pub generics: Vec<GenericParam>,
    pub params: Vec<Param>,
    /// A trailing `...`: a variadic C function (`extern "c"` only).
    pub variadic: bool,
    pub ret: Option<Type>,
    pub effects: Vec<Ident>,
    pub requires: Vec<Expr>,
    pub ensures: Vec<Ensures>,
    pub body: Option<Block>,
    /// End of the signature (after return type and effects): where a missing effect is inserted.
    pub sig_end: u32,
}

#[derive(Debug)]
pub struct Field {
    pub doc: Option<String>,
    pub vis: Vis,
    pub name: Ident,
    pub ty: Type,
}

#[derive(Debug)]
pub struct StructDecl {
    pub name: Ident,
    pub generics: Vec<GenericParam>,
    pub fields: Vec<Field>,
    pub invariants: Vec<Expr>,
}

#[derive(Debug)]
pub enum VariantKind {
    Unit,
    Tuple(Vec<Type>),
    Struct(Vec<Field>),
}

#[derive(Debug)]
pub struct Variant {
    pub doc: Option<String>,
    pub name: Ident,
    pub kind: VariantKind,
}

#[derive(Debug)]
pub struct EnumDecl {
    pub name: Ident,
    pub generics: Vec<GenericParam>,
    pub variants: Vec<Variant>,
}

#[derive(Debug)]
pub struct TraitDecl {
    pub name: Ident,
    pub generics: Vec<GenericParam>,
    pub supertraits: Vec<Type>,
    pub items: Vec<Item>,
}

#[derive(Debug)]
pub struct ImplDecl {
    pub generics: Vec<GenericParam>,
    pub trait_: Option<Type>,
    pub target: Type,
    pub items: Vec<Item>,
}

#[derive(Debug)]
pub struct ConstDecl {
    pub name: Ident,
    pub ty: Option<Type>,
    pub value: Expr,
}

#[derive(Debug)]
pub struct TypeAlias {
    pub name: Ident,
    pub generics: Vec<GenericParam>,
    pub ty: Type,
}

#[derive(Debug)]
pub struct TestDecl {
    pub name: String,
    /// Non-empty for property tests (`prop`).
    pub params: Vec<Param>,
    pub is_prop: bool,
    pub body: Block,
}

#[derive(Debug)]
pub struct ExternBlock {
    pub abi: String,
    pub items: Vec<Item>,
}

// ---------------------------------------------------------------- types

#[derive(Clone, Debug)]
pub struct Type {
    pub kind: TypeKind,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub enum TypeArg {
    Type(Type),
    Const(Box<Expr>),
}

#[derive(Clone, Debug)]
pub enum TypeKind {
    /// `a.b.Name[Args]`
    Path { path: Vec<Ident>, args: Vec<TypeArg> },
    SelfType,
    Unit,
    Tuple(Vec<Type>),
    Fn { params: Vec<Type>, ret: Box<Type>, effects: Vec<Ident> },
    Dyn(Box<Type>),
    Error,
}

// ---------------------------------------------------------------- patterns

#[derive(Clone, Debug)]
pub struct Pat {
    pub kind: PatKind,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub enum PatKind {
    Wild,
    Bind(Ident),
    Lit(Box<Expr>),
    Range { lo: Box<Expr>, hi: Box<Expr>, inclusive: bool },
    Tuple(Vec<Pat>),
    /// `none`, `Circle`, `Shape.Circle`
    Path(Vec<Ident>),
    /// `some(x)`, `Circle(r)`
    Variant { path: Vec<Ident>, args: Vec<Pat> },
    /// `Rect { w, h: height, .. }`
    Struct { path: Vec<Ident>, fields: Vec<(Ident, Option<Pat>)>, rest: bool },
    Or(Vec<Pat>),
    Error,
}

// ---------------------------------------------------------------- expressions

#[derive(Clone, Debug)]
pub struct Block {
    pub stmts: Vec<Stmt>,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct Stmt {
    pub kind: StmtKind,
    pub span: Span,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AssignOp {
    Set,
    Add,
    Sub,
    Mul,
    Div,
    Rem,
}

#[derive(Clone, Debug)]
pub enum StmtKind {
    Let { pat: Pat, ty: Option<Type>, init: Expr },
    Var { name: Ident, ty: Option<Type>, init: Expr },
    Assign { op: AssignOp, place: Expr, value: Expr },
    Defer(Expr),
    Assert { cond: Expr, msg: Option<Expr> },
    Expr(Expr),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BinOp {
    Or,
    And,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    BitOr,
    BitXor,
    BitAnd,
    Shl,
    Shr,
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Pow,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnOp {
    Neg,
    Not,
    BitNot,
}

#[derive(Clone, Debug)]
pub enum StrPart {
    Lit(String),
    Expr(Expr),
}

#[derive(Clone, Debug)]
pub struct Arg {
    pub mode: ParamMode,
    pub expr: Expr,
}

#[derive(Clone, Debug)]
pub struct Arm {
    pub pat: Pat,
    pub guard: Option<Expr>,
    pub body: Expr,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct ClosureParam {
    pub name: Ident,
    pub ty: Option<Type>,
}

#[derive(Clone, Debug)]
pub struct FieldInit {
    pub name: Ident,
    /// `None` for shorthand `Point { x, y }`.
    pub value: Option<Expr>,
}

#[derive(Clone, Debug)]
pub struct Expr {
    pub kind: ExprKind,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub enum ExprKind {
    Int(u128),
    Float(f64),
    Str(Vec<StrPart>),
    Char(char),
    Bool(bool),
    Unit,
    Ident(String),
    SelfValue,
    SelfType,
    Tuple(Vec<Expr>),
    List(Vec<Expr>),
    StructLit { ty: Box<Expr>, fields: Vec<FieldInit> },
    Unary { op: UnOp, expr: Box<Expr> },
    Binary { op: BinOp, lhs: Box<Expr>, rhs: Box<Expr> },
    Range { lo: Option<Box<Expr>>, hi: Option<Box<Expr>>, inclusive: bool },
    Call { callee: Box<Expr>, args: Vec<Arg> },
    /// `e[args]`: indexing, or generic instantiation (`decode[User]`) — resolved later.
    Index { base: Box<Expr>, args: Vec<Expr> },
    Field { base: Box<Expr>, name: Ident },
    TupleField { base: Box<Expr>, index: u32 },
    Try(Box<Expr>),
    If { cond: Box<Expr>, then: Block, else_: Option<Box<Expr>> },
    Match { scrutinee: Box<Expr>, arms: Vec<Arm> },
    For { pat: Pat, iter: Box<Expr>, body: Block },
    While { cond: Box<Expr>, body: Block },
    Loop(Block),
    Block(Block),
    Closure { params: Vec<ClosureParam>, ret: Option<Type>, body: Box<Expr> },
    Return(Option<Box<Expr>>),
    Break(Option<Box<Expr>>),
    Continue,
    Comptime(Box<Expr>),
    Unsafe(Block),
    With { name: Ident, value: Box<Expr>, body: Block },
    Error,
}

/// The parts of `comptime for x in base.fields { .. }` (or `.variants`), given what follows
/// `comptime`: a loop over the fields or variants of a type, unrolled when the program is lowered.
pub fn reflect_loop(inner: &Expr) -> Option<(&Pat, &Expr, &str, &Block)> {
    if let ExprKind::For { pat, iter, body } = &inner.kind
        && let ExprKind::Field { base, name } = &iter.kind
        && (name.name == "fields" || name.name == "variants")
    {
        return Some((pat, base, &name.name, body));
    }
    None
}
