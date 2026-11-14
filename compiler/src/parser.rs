//! Recursive-descent parser with error recovery: a broken file still yields
//! an AST and every syntax error is reported in a single pass.

use crate::ast::*;
use crate::diag::Diag;
use crate::lexer;
use crate::source::{SourceFile, Span};
use crate::token::{StrPiece, Tok, Token};

pub fn parse(file: &SourceFile, diags: &mut Vec<Diag>) -> Module {
    parse_range(file, 0, file.root_len(), diags)
}

/// Parse `file.text[lo..hi]` as a module; spans stay relative to the whole text.
pub fn parse_range(file: &SourceFile, lo: usize, hi: usize, diags: &mut Vec<Diag>) -> Module {
    let lexed = lexer::lex_range(&file.text, lo, hi, diags);
    let mut p = Parser { file, toks: lexed.tokens, pos: 0, diags, no_struct: false, holes: vec![] };
    p.module()
}

/// Parse a standalone expression from `file.text[span]` (string interpolation).
/// A `_` inside belongs to the enclosing call argument (`xs.map("{_}!")`): `holes` is the caller's stack.
fn parse_sub_expr(file: &SourceFile, span: Span, diags: &mut Vec<Diag>, holes: &mut Vec<Option<Vec<Ident>>>) -> Expr {
    let lexed = lexer::lex_range(&file.text, span.lo as usize, span.hi as usize, diags);
    let mut p = Parser { file, toks: lexed.tokens, pos: 0, diags, no_struct: false, holes: std::mem::take(holes) };
    let e = p.expr();
    p.skip_nl();
    if !p.at(&Tok::Eof) {
        let sp = p.span();
        p.error("E0100", sp, format!("unexpected {} in string interpolation", p.peek().describe()));
    }
    *holes = p.holes;
    e
}

struct Parser<'a> {
    file: &'a SourceFile,
    toks: Vec<Token>,
    pos: usize,
    diags: &'a mut Vec<Diag>,
    /// Disallow `Name { ... }` struct literals (in `if`/`while`/`match`/`for` heads).
    no_struct: bool,
    /// Open call arguments (`Some`: the `_` placeholders found so far) and closure bodies (`None`: `_` is not allowed).
    holes: Vec<Option<Vec<Ident>>>,
}

type PResult<T> = Result<T, ()>;

fn same(a: &Tok, b: &Tok) -> bool {
    std::mem::discriminant(a) == std::mem::discriminant(b)
}

fn is_upper(s: &str) -> bool {
    s.starts_with(|c: char| c.is_ascii_uppercase())
}

impl<'a> Parser<'a> {
    // ------------------------------------------------------------ helpers

    fn peek(&self) -> &Tok {
        &self.toks[self.pos].tok
    }

    fn peek_at(&self, n: usize) -> &Tok {
        &self.toks[(self.pos + n).min(self.toks.len() - 1)].tok
    }

    fn span(&self) -> Span {
        self.toks[self.pos].span
    }

    fn prev_span(&self) -> Span {
        if self.pos == 0 { Span::default() } else { self.toks[self.pos - 1].span }
    }

    fn at(&self, t: &Tok) -> bool {
        same(self.peek(), t)
    }

    fn bump(&mut self) -> Token {
        let t = self.toks[self.pos].clone();
        if self.pos < self.toks.len() - 1 {
            self.pos += 1;
        }
        t
    }

    fn eat(&mut self, t: &Tok) -> bool {
        if self.at(t) {
            self.bump();
            true
        } else {
            false
        }
    }

    fn error(&mut self, code: &'static str, span: Span, msg: impl Into<String>) {
        // Avoid cascades: one error per token position.
        if let Some(last) = self.diags.last()
            && last.span == span
            && last.code.starts_with("E01")
        {
            return;
        }
        self.diags.push(Diag::error(code, span, msg));
    }

    fn expect(&mut self, t: &Tok) -> PResult<Span> {
        if self.at(t) {
            Ok(self.bump().span)
        } else {
            let sp = self.span();
            let found = self.peek().describe();
            self.error("E0100", sp, format!("expected `{}`, found {found}", t.text()));
            Err(())
        }
    }

    fn skip_nl(&mut self) {
        while self.at(&Tok::Newline) {
            self.bump();
        }
    }

    /// True if the next non-newline token is `t`.
    fn at_after_nl(&self, t: &Tok) -> bool {
        let mut i = self.pos;
        while same(&self.toks[i].tok, &Tok::Newline) {
            i += 1;
        }
        same(&self.toks[i].tok, t)
    }

    fn ident(&mut self) -> PResult<Ident> {
        match self.peek().clone() {
            Tok::Ident(name) => {
                let span = self.bump().span;
                Ok(Ident { name, span })
            }
            t => {
                let sp = self.span();
                let msg = if t.text().chars().all(|c| c.is_ascii_alphabetic()) && !t.text().is_empty() {
                    format!("expected identifier, found keyword `{}`", t.text())
                } else {
                    format!("expected identifier, found {}", t.describe())
                };
                self.error("E0100", sp, msg);
                Err(())
            }
        }
    }

    /// Statement/item terminator: newline, or lookahead `}` / EOF.
    fn end_line(&mut self) -> PResult<()> {
        match self.peek() {
            Tok::Newline => {
                self.bump();
                Ok(())
            }
            Tok::RBrace | Tok::Eof => Ok(()),
            t => {
                let sp = self.span();
                let msg = format!("expected end of line, found {}", t.describe());
                self.error("E0102", sp, msg);
                Err(())
            }
        }
    }

    /// Skip to the end of the current line at the current brace depth.
    fn recover_line(&mut self) {
        let mut depth = 0i32;
        loop {
            match self.peek() {
                Tok::Eof => return,
                Tok::LBrace => depth += 1,
                Tok::RBrace => {
                    if depth == 0 {
                        return;
                    }
                    depth -= 1;
                    if depth == 0 && self.peek_at(1) == &Tok::Newline {
                        self.bump();
                        self.bump();
                        return;
                    }
                }
                Tok::Newline if depth == 0 => {
                    self.bump();
                    return;
                }
                _ => {}
            }
            self.bump();
        }
    }

    fn with_struct<T>(&mut self, allowed: bool, f: impl FnOnce(&mut Self) -> T) -> T {
        let saved = self.no_struct;
        self.no_struct = !allowed;
        let r = f(self);
        self.no_struct = saved;
        r
    }

    // ------------------------------------------------------------ items

    fn module(&mut self) -> Module {
        let mut items = vec![];
        let mut script: Vec<Stmt> = vec![];
        loop {
            self.skip_nl();
            if self.at(&Tok::Eof) {
                break;
            }
            if self.at(&Tok::RBrace) {
                let sp = self.span();
                self.error("E0005", sp, "unmatched `}`");
                self.bump();
                continue;
            }
            // A statement at the top of a file belongs to `main`, as in a script.
            if self.starts_script_statement() {
                while matches!(self.peek(), Tok::Doc(_) | Tok::Newline) {
                    self.bump();
                }
                match self.stmt() {
                    Ok(s) => {
                        script.push(s);
                        if self.end_line().is_err() {
                            self.recover_line();
                        }
                    }
                    Err(()) => self.recover_line(),
                }
                continue;
            }
            match self.item() {
                Ok(it) => {
                    items.push(it);
                    if self.end_line().is_err() {
                        self.recover_line();
                    }
                }
                Err(()) => self.recover_line(),
            }
        }
        if let (Some(first), Some(last)) = (script.first(), script.last()) {
            let (lo, hi) = (first.span, last.span);
            if items.iter().any(|i| matches!(&i.kind, ItemKind::Fn(f) if f.name.name == "main")) {
                self.error("E0102", lo, "statements at the top of a file are the body of `main`, but the file also defines `fn main`");
            } else {
                let at = Span::new(lo.lo, lo.lo);
                let body = Block { stmts: script, span: lo.to(hi) };
                let main = FnDecl { name: Ident { name: "main".into(), span: at }, generics: vec![], params: vec![], variadic: false, ret: None, effects: vec![], requires: vec![], ensures: vec![], body: Some(body), sig_end: lo.lo };
                items.push(Item { doc: None, attrs: vec![], vis: Vis::Private, kind: ItemKind::Fn(main), span: lo.to(hi), origin: None });
            }
        }
        Module { items }
    }

    /// Whether the next token begins a statement that is not an item: what a script
    /// is made of.
    fn starts_script_statement(&self) -> bool {
        let mut i = 0;
        while matches!(self.peek_at(i), Tok::Doc(_) | Tok::Newline) {
            i += 1;
        }
        matches!(self.peek_at(i), Tok::Let | Tok::Var | Tok::For | Tok::While | Tok::Loop | Tok::If | Tok::Match | Tok::Defer | Tok::Assert | Tok::Ident(_))
    }

    fn doc(&mut self) -> Option<String> {
        let mut lines = vec![];
        loop {
            match self.peek() {
                Tok::Doc(s) => {
                    lines.push(s.clone());
                    self.bump();
                    self.skip_nl();
                }
                _ => break,
            }
        }
        if lines.is_empty() { None } else { Some(lines.join("\n")) }
    }

    fn attrs(&mut self) -> PResult<Vec<Attr>> {
        let mut attrs = vec![];
        while self.at(&Tok::At) {
            let lo = self.bump().span;
            let name = self.ident()?;
            let mut args = vec![];
            if self.eat(&Tok::LParen) {
                while !self.at(&Tok::RParen) {
                    args.push(self.expr());
                    if !self.eat(&Tok::Comma) {
                        break;
                    }
                }
                self.expect(&Tok::RParen)?;
            }
            attrs.push(Attr { name, args, span: lo.to(self.prev_span()) });
            self.skip_nl();
        }
        Ok(attrs)
    }

    fn vis(&mut self) -> Vis {
        if !self.eat(&Tok::Pub) {
            return Vis::Private;
        }
        if self.at(&Tok::LParen) && matches!(self.peek_at(1), Tok::Ident(s) if s == "pkg") && self.peek_at(2) == &Tok::RParen {
            self.bump();
            self.bump();
            self.bump();
            return Vis::PubPkg;
        }
        Vis::Pub
    }

    fn item(&mut self) -> PResult<Item> {
        let doc = self.doc();
        let lo = self.span();
        let attrs = self.attrs()?;
        let vis = self.vis();
        let kind = match self.peek() {
            Tok::Use => self.use_decl()?,
            // `@intrinsic` functions are implemented by the compiler and have no body.
            Tok::Fn => ItemKind::Fn(self.fn_decl(attrs.iter().any(|a| a.name.name == "intrinsic"))?),
            Tok::Struct => self.struct_decl()?,
            Tok::Enum => self.enum_decl()?,
            Tok::Trait => self.trait_decl()?,
            Tok::Impl => self.impl_decl()?,
            Tok::Const => self.const_decl()?,
            Tok::Type => self.type_alias()?,
            Tok::Test | Tok::Prop => self.test_decl()?,
            Tok::Extern => self.extern_block()?,
            t => {
                let sp = self.span();
                let msg = format!("expected an item (fn, struct, enum, trait, impl, use, const, type, test), found {}", t.describe());
                self.error("E0101", sp, msg);
                return Err(());
            }
        };
        Ok(Item { doc, attrs, vis, kind, span: lo.to(self.prev_span()), origin: None })
    }

    fn path_idents(&mut self) -> PResult<Vec<Ident>> {
        let mut path = vec![self.ident()?];
        while self.at(&Tok::Dot) && matches!(self.peek_at(1), Tok::Ident(_)) {
            self.bump();
            path.push(self.ident()?);
        }
        Ok(path)
    }

    fn use_decl(&mut self) -> PResult<ItemKind> {
        self.bump();
        let path = self.path_idents()?;
        let alias = if self.eat(&Tok::As) { Some(self.ident()?) } else { None };
        Ok(ItemKind::Use(UseDecl { path, alias }))
    }

    fn generics(&mut self) -> PResult<Vec<GenericParam>> {
        let mut gs = vec![];
        if !self.eat(&Tok::LBracket) {
            return Ok(gs);
        }
        while !self.at(&Tok::RBracket) {
            let name = self.ident()?;
            let mut bounds = vec![];
            if self.eat(&Tok::Colon) {
                bounds.push(self.ty()?);
                while self.eat(&Tok::Plus) {
                    bounds.push(self.ty()?);
                }
            }
            gs.push(GenericParam { name, bounds });
            if !self.eat(&Tok::Comma) {
                break;
            }
        }
        self.expect(&Tok::RBracket)?;
        Ok(gs)
    }

    fn param_mode(&mut self) -> ParamMode {
        if self.eat(&Tok::Mut) {
            ParamMode::Mut
        } else if self.eat(&Tok::Own) {
            ParamMode::Own
        } else {
            ParamMode::Borrow
        }
    }

    fn params(&mut self) -> PResult<Vec<Param>> {
        Ok(self.params_variadic()?.0)
    }

    /// Parameters, and whether they end with `...` (checked by the resolver: only C functions may).
    fn params_variadic(&mut self) -> PResult<(Vec<Param>, bool)> {
        self.expect(&Tok::LParen)?;
        let mut ps = vec![];
        let mut variadic = false;
        while !self.at(&Tok::RParen) {
            if self.eat(&Tok::Ellipsis) {
                variadic = true;
                break;
            }
            let lo = self.span();
            let mode = self.param_mode();
            if self.at(&Tok::SelfValue) {
                let span = self.bump().span;
                ps.push(Param { mode, name: Ident { name: "self".into(), span }, ty: None, span: lo.to(span) });
            } else {
                let name = self.ident()?;
                self.expect(&Tok::Colon)?;
                let ty = self.ty()?;
                ps.push(Param { mode, name, ty: Some(ty), span: lo.to(self.prev_span()) });
            }
            if !self.eat(&Tok::Comma) {
                break;
            }
        }
        self.expect(&Tok::RParen)?;
        Ok((ps, variadic))
    }

    fn effects(&mut self) -> PResult<Vec<Ident>> {
        let mut es = vec![];
        while self.eat(&Tok::Bang) {
            // `unsafe` is a keyword but also an effect name.
            if self.at(&Tok::Unsafe) {
                let span = self.bump().span;
                es.push(Ident { name: "unsafe".into(), span });
            } else {
                es.push(self.ident()?);
            }
        }
        Ok(es)
    }

    /// `body_optional`: trait methods and extern declarations may omit the body.
    fn fn_decl(&mut self, body_optional: bool) -> PResult<FnDecl> {
        self.bump();
        let name = self.ident()?;
        let generics = self.generics()?;
        let (params, variadic) = self.params_variadic()?;
        let ret = if self.eat(&Tok::Arrow) { Some(self.ty()?) } else { None };
        let effects = self.effects()?;
        let sig_end = self.prev_span().hi;
        let mut requires = vec![];
        let mut ensures = vec![];
        loop {
            if self.at_after_nl(&Tok::Requires) {
                self.skip_nl();
                self.bump();
                requires.push(self.with_struct(false, |p| p.expr()));
            } else if self.at_after_nl(&Tok::Ensures) {
                self.skip_nl();
                self.bump();
                let binding = if self.at(&Tok::Pipe) {
                    self.bump();
                    let b = self.ident()?;
                    self.expect(&Tok::Pipe)?;
                    Some(b)
                } else {
                    None
                };
                let cond = self.with_struct(false, |p| p.expr());
                ensures.push(Ensures { binding, cond });
            } else {
                break;
            }
        }
        let body = if self.at_after_nl(&Tok::LBrace) {
            self.skip_nl();
            Some(self.block()?)
        } else {
            if !body_optional {
                let sp = self.span();
                self.error("E0105", sp, format!("function `{}` needs a body `{{ ... }}`", name.name));
                return Err(());
            }
            None
        };
        Ok(FnDecl { name, generics, params, variadic, ret, effects, requires, ensures, body, sig_end })
    }

    fn field(&mut self) -> PResult<Field> {
        let doc = self.doc();
        let vis = self.vis();
        let name = self.ident()?;
        self.expect(&Tok::Colon)?;
        let ty = self.ty()?;
        Ok(Field { doc, vis, name, ty })
    }

    /// Comma or newline separated list inside `{ }` until `}`.
    fn brace_list(&mut self, mut each: impl FnMut(&mut Self) -> PResult<()>) -> PResult<()> {
        self.expect(&Tok::LBrace)?;
        loop {
            self.skip_nl();
            if self.at(&Tok::RBrace) || self.at(&Tok::Eof) {
                break;
            }
            if each(self).is_err() {
                // Recover to the next separator.
                while !matches!(self.peek(), Tok::Comma | Tok::Newline | Tok::RBrace | Tok::Eof) {
                    if self.at(&Tok::LBrace) {
                        self.recover_line();
                    } else {
                        self.bump();
                    }
                }
            }
            if !self.eat(&Tok::Comma) && !self.at(&Tok::Newline) && !self.at(&Tok::RBrace) {
                let sp = self.span();
                let msg = format!("expected `,`, end of line or `}}`, found {}", self.peek().describe());
                self.error("E0100", sp, msg);
                return Err(());
            }
        }
        self.expect(&Tok::RBrace)?;
        Ok(())
    }

    fn struct_decl(&mut self) -> PResult<ItemKind> {
        self.bump();
        let name = self.ident()?;
        let generics = self.generics()?;
        let mut fields = vec![];
        let mut invariants = vec![];
        self.brace_list(|p| {
            if p.eat(&Tok::Invariant) {
                invariants.push(p.expr());
            } else {
                fields.push(p.field()?);
            }
            Ok(())
        })?;
        Ok(ItemKind::Struct(StructDecl { name, generics, fields, invariants }))
    }

    fn enum_decl(&mut self) -> PResult<ItemKind> {
        self.bump();
        let name = self.ident()?;
        let generics = self.generics()?;
        let mut variants = vec![];
        self.brace_list(|p| {
            let doc = p.doc();
            let name = p.ident()?;
            let kind = if p.eat(&Tok::LParen) {
                let mut tys = vec![];
                while !p.at(&Tok::RParen) {
                    tys.push(p.ty()?);
                    if !p.eat(&Tok::Comma) {
                        break;
                    }
                }
                p.expect(&Tok::RParen)?;
                VariantKind::Tuple(tys)
            } else if p.at(&Tok::LBrace) {
                let mut fs = vec![];
                p.brace_list(|p| {
                    fs.push(p.field()?);
                    Ok(())
                })?;
                VariantKind::Struct(fs)
            } else {
                VariantKind::Unit
            };
            variants.push(Variant { doc, name, kind });
            Ok(())
        })?;
        Ok(ItemKind::Enum(EnumDecl { name, generics, variants }))
    }

    /// Items inside `trait { }`, `impl { }` and `extern { }`: only functions (and consts).
    fn member_items(&mut self, body_optional: bool) -> PResult<Vec<Item>> {
        self.expect(&Tok::LBrace)?;
        let mut items = vec![];
        loop {
            self.skip_nl();
            if self.at(&Tok::RBrace) || self.at(&Tok::Eof) {
                break;
            }
            let doc = self.doc();
            let lo = self.span();
            let r = (|| -> PResult<Item> {
                let attrs = self.attrs()?;
                let vis = self.vis();
                let kind = match self.peek() {
                    Tok::Fn => ItemKind::Fn(self.fn_decl(body_optional || attrs.iter().any(|a| a.name.name == "intrinsic"))?),
                    Tok::Const => self.const_decl()?,
                    t => {
                        let sp = self.span();
                        let msg = format!("expected `fn` or `const`, found {}", t.describe());
                        self.error("E0101", sp, msg);
                        return Err(());
                    }
                };
                Ok(Item { doc, attrs, vis, kind, span: lo.to(self.prev_span()), origin: None })
            })();
            match r {
                Ok(it) => {
                    items.push(it);
                    if self.end_line().is_err() {
                        self.recover_line();
                    }
                }
                Err(()) => self.recover_line(),
            }
        }
        self.expect(&Tok::RBrace)?;
        Ok(items)
    }

    fn trait_decl(&mut self) -> PResult<ItemKind> {
        self.bump();
        let name = self.ident()?;
        let generics = self.generics()?;
        let mut supertraits = vec![];
        if self.eat(&Tok::Colon) {
            supertraits.push(self.ty()?);
            while self.eat(&Tok::Plus) {
                supertraits.push(self.ty()?);
            }
        }
        let items = self.member_items(true)?;
        Ok(ItemKind::Trait(TraitDecl { name, generics, supertraits, items }))
    }

    fn impl_decl(&mut self) -> PResult<ItemKind> {
        self.bump();
        let generics = self.generics()?;
        let first = self.ty()?;
        let (trait_, target) = if self.eat(&Tok::For) { (Some(first), self.ty()?) } else { (None, first) };
        let items = self.member_items(false)?;
        Ok(ItemKind::Impl(ImplDecl { generics, trait_, target, items }))
    }

    fn const_decl(&mut self) -> PResult<ItemKind> {
        self.bump();
        let name = self.ident()?;
        let ty = if self.eat(&Tok::Colon) { Some(self.ty()?) } else { None };
        self.expect(&Tok::Eq)?;
        let value = self.expr();
        Ok(ItemKind::Const(ConstDecl { name, ty, value }))
    }

    fn type_alias(&mut self) -> PResult<ItemKind> {
        self.bump();
        let name = self.ident()?;
        let generics = self.generics()?;
        self.expect(&Tok::Eq)?;
        let ty = self.ty()?;
        Ok(ItemKind::TypeAlias(TypeAlias { name, generics, ty }))
    }

    fn plain_string(&mut self) -> PResult<String> {
        match self.peek().clone() {
            Tok::Str(pieces) => {
                let sp = self.bump().span;
                let mut s = String::new();
                for p in pieces {
                    match p {
                        StrPiece::Lit(l) => s.push_str(&l),
                        StrPiece::Expr(_) => {
                            self.error("E0107", sp, "expected a plain string literal without `{...}` interpolation");
                            return Err(());
                        }
                    }
                }
                Ok(s)
            }
            t => {
                let sp = self.span();
                self.error("E0100", sp, format!("expected a string literal, found {}", t.describe()));
                Err(())
            }
        }
    }

    fn test_decl(&mut self) -> PResult<ItemKind> {
        let is_prop = self.bump().tok == Tok::Prop;
        let name = self.plain_string()?;
        let params = if is_prop { self.params()? } else { vec![] };
        let body = self.block()?;
        Ok(ItemKind::Test(TestDecl { name, params, is_prop, body }))
    }

    fn extern_block(&mut self) -> PResult<ItemKind> {
        self.bump();
        let abi = self.plain_string()?;
        let items = self.member_items(true)?;
        Ok(ItemKind::Extern(ExternBlock { abi, items }))
    }

    // ------------------------------------------------------------ types

    fn ty(&mut self) -> PResult<Type> {
        let lo = self.span();
        let kind = match self.peek().clone() {
            Tok::LParen => {
                self.bump();
                if self.eat(&Tok::RParen) {
                    TypeKind::Unit
                } else {
                    let mut tys = vec![self.ty()?];
                    while self.eat(&Tok::Comma) {
                        if self.at(&Tok::RParen) {
                            break;
                        }
                        tys.push(self.ty()?);
                    }
                    self.expect(&Tok::RParen)?;
                    if tys.len() == 1 { tys.pop().unwrap().kind } else { TypeKind::Tuple(tys) }
                }
            }
            Tok::Pipe => {
                self.bump();
                let mut params = vec![];
                while !self.at(&Tok::Pipe) {
                    params.push(self.ty()?);
                    if !self.eat(&Tok::Comma) {
                        break;
                    }
                }
                self.expect(&Tok::Pipe)?;
                if !self.at(&Tok::Arrow) {
                    let sp = self.span();
                    self.error("E0111", sp, "function type needs a return type: `|A| -> R` (use `-> ()` for none)");
                    return Err(());
                }
                self.bump();
                let ret = Box::new(self.ty()?);
                let effects = self.effects()?;
                TypeKind::Fn { params, ret, effects }
            }
            Tok::Dyn => {
                self.bump();
                TypeKind::Dyn(Box::new(self.ty()?))
            }
            Tok::SelfType => {
                self.bump();
                TypeKind::SelfType
            }
            Tok::Fn => {
                let sp = self.span();
                self.error("E0111", sp, "function types are written `|A, B| -> R`, not `fn(A, B) -> R`");
                return Err(());
            }
            Tok::Ident(_) => {
                let path = self.path_idents()?;
                let mut args = vec![];
                if self.at(&Tok::Lt) {
                    let sp = self.span();
                    self.error("E0110", sp, "generic arguments use square brackets: `List[Int]`");
                    return Err(());
                }
                if self.eat(&Tok::LBracket) {
                    while !self.at(&Tok::RBracket) {
                        if matches!(self.peek(), Tok::Int(_)) || self.at(&Tok::Comptime) {
                            args.push(TypeArg::Const(Box::new(self.expr())));
                        } else {
                            args.push(TypeArg::Type(self.ty()?));
                        }
                        if !self.eat(&Tok::Comma) {
                            break;
                        }
                    }
                    self.expect(&Tok::RBracket)?;
                }
                TypeKind::Path { path, args }
            }
            t => {
                let sp = self.span();
                self.error("E0108", sp, format!("expected a type, found {}", t.describe()));
                return Err(());
            }
        };
        Ok(Type { kind, span: lo.to(self.prev_span()) })
    }

    // ------------------------------------------------------------ statements

    fn block(&mut self) -> PResult<Block> {
        let lo = self.expect(&Tok::LBrace)?;
        let mut stmts = vec![];
        let saved = self.no_struct;
        self.no_struct = false;
        loop {
            self.skip_nl();
            if self.at(&Tok::RBrace) || self.at(&Tok::Eof) {
                break;
            }
            match self.stmt() {
                Ok(s) => {
                    stmts.push(s);
                    if self.end_line().is_err() {
                        self.recover_line();
                    }
                }
                Err(()) => self.recover_line(),
            }
        }
        self.no_struct = saved;
        let hi = self.expect(&Tok::RBrace).unwrap_or(self.prev_span());
        Ok(Block { stmts, span: lo.to(hi) })
    }

    fn stmt(&mut self) -> PResult<Stmt> {
        let lo = self.span();
        let kind = match self.peek() {
            Tok::Let => {
                self.bump();
                let pat = self.pat()?;
                let ty = if self.eat(&Tok::Colon) { Some(self.ty()?) } else { None };
                self.expect(&Tok::Eq)?;
                StmtKind::Let { pat, ty, init: self.expr() }
            }
            Tok::Var => {
                self.bump();
                let name = self.ident()?;
                let ty = if self.eat(&Tok::Colon) { Some(self.ty()?) } else { None };
                self.expect(&Tok::Eq)?;
                StmtKind::Var { name, ty, init: self.expr() }
            }
            Tok::Defer => {
                self.bump();
                StmtKind::Defer(self.expr())
            }
            Tok::Assert => {
                self.bump();
                let cond = self.expr();
                let msg = if self.eat(&Tok::Comma) { Some(self.expr()) } else { None };
                StmtKind::Assert { cond, msg }
            }
            Tok::Fn | Tok::Struct | Tok::Enum | Tok::Impl | Tok::Trait | Tok::Use => {
                let sp = self.span();
                self.error("E0100", sp, "items must be declared at module level; use a closure `|x| ...` for local functions");
                return Err(());
            }
            _ => {
                let e = self.expr();
                match assign_op(self.peek()) {
                    Some(op) => {
                        self.bump();
                        StmtKind::Assign { op, place: e, value: self.expr() }
                    }
                    None => StmtKind::Expr(e),
                }
            }
        };
        Ok(Stmt { kind, span: lo.to(self.prev_span()) })
    }

    // ------------------------------------------------------------ expressions

    fn mk(&self, kind: ExprKind, lo: Span) -> Expr {
        Expr { kind, span: lo.to(self.prev_span()) }
    }

    fn err_expr(&self) -> Expr {
        Expr { kind: ExprKind::Error, span: self.span() }
    }

    pub fn expr(&mut self) -> Expr {
        self.range()
    }

    fn starts_expr(&self) -> bool {
        !matches!(
            self.peek(),
            Tok::Newline | Tok::Eof | Tok::RParen | Tok::RBracket | Tok::RBrace | Tok::Comma | Tok::FatArrow | Tok::Eq
        ) && !(self.no_struct && self.at(&Tok::LBrace))
    }

    fn range(&mut self) -> Expr {
        let lo = self.span();
        if matches!(self.peek(), Tok::DotDot | Tok::DotDotEq) {
            let inclusive = self.bump().tok == Tok::DotDotEq;
            let hi = Some(Box::new(self.binary(1)));
            return self.mk(ExprKind::Range { lo: None, hi, inclusive }, lo);
        }
        let lhs = self.binary(1);
        if matches!(self.peek(), Tok::DotDot | Tok::DotDotEq) {
            let inclusive = self.bump().tok == Tok::DotDotEq;
            let hi = if self.starts_expr() { Some(Box::new(self.binary(1))) } else { None };
            return self.mk(ExprKind::Range { lo: Some(Box::new(lhs)), hi, inclusive }, lo);
        }
        lhs
    }

    fn binop(&self) -> Option<(BinOp, u8)> {
        Some(match self.peek() {
            Tok::Or => (BinOp::Or, 1),
            Tok::And => (BinOp::And, 2),
            Tok::EqEq => (BinOp::Eq, 4),
            Tok::NotEq => (BinOp::Ne, 4),
            Tok::Lt => (BinOp::Lt, 4),
            Tok::Le => (BinOp::Le, 4),
            Tok::Gt => (BinOp::Gt, 4),
            Tok::Ge => (BinOp::Ge, 4),
            Tok::Pipe => (BinOp::BitOr, 5),
            Tok::Caret => (BinOp::BitXor, 6),
            Tok::Amp => (BinOp::BitAnd, 7),
            Tok::Shl => (BinOp::Shl, 8),
            Tok::Shr => (BinOp::Shr, 8),
            Tok::Plus => (BinOp::Add, 9),
            Tok::Minus => (BinOp::Sub, 9),
            Tok::Star => (BinOp::Mul, 10),
            Tok::Slash => (BinOp::Div, 10),
            Tok::Percent => (BinOp::Rem, 10),
            _ => return None,
        })
    }

    /// Precedence climbing. Levels: or 1, and 2, not 3, comparison 4 (non-associative),
    /// | 5, ^ 6, & 7, shifts 8, + - 9, * / % 10; `**` is handled with the prefix operators (binds tighter, right-associative).
    fn binary(&mut self, min: u8) -> Expr {
        let lo = self.span();
        let mut lhs = if min <= 3 && self.at(&Tok::Not) {
            self.bump();
            let e = self.binary(4);
            self.mk(ExprKind::Unary { op: UnOp::Not, expr: Box::new(e) }, lo)
        } else {
            self.unary()
        };
        while let Some((op, prec)) = self.binop() {
            if prec < min {
                break;
            }
            let op_span = self.bump().span;
            let rhs = self.binary(prec + 1);
            lhs = Expr { span: lhs.span.to(rhs.span), kind: ExprKind::Binary { op, lhs: Box::new(lhs), rhs: Box::new(rhs) } };
            if prec == 4 && matches!(self.binop(), Some((_, 4))) {
                let sp = self.span();
                let mut d = Diag::error("E0104", op_span.to(sp), "comparison operators cannot be chained; combine with `and`")
                    .note("`a < b < c` must be written `a < b and b < c`");
                if let ExprKind::Binary { rhs, .. } = &lhs.kind {
                    let middle = self.file.slice(rhs.span).to_string();
                    d = d.fix(Span::new(sp.lo, sp.lo), format!("and {middle} "));
                }
                self.diags.push(d);
            }
        }
        lhs
    }

    fn unary(&mut self) -> Expr {
        let lo = self.span();
        let op = match self.peek() {
            Tok::Minus => UnOp::Neg,
            Tok::Tilde => UnOp::BitNot,
            Tok::Bang => {
                let sp = self.span();
                self.diags.push(Diag::error("E0106", sp, "use `not` instead of `!`").fix(sp, "not "));
                UnOp::Not
            }
            _ => {
                // `**` binds tighter than a prefix operator on its left and is right-associative:
                // `-2 ** 2` is `-(2 ** 2)`, `2 ** -1` is allowed, `a ** b ** c` is `a ** (b ** c)`.
                let base = self.postfix();
                if self.at(&Tok::StarStar) {
                    self.bump();
                    let exp = self.unary();
                    return Expr { span: base.span.to(exp.span), kind: ExprKind::Binary { op: BinOp::Pow, lhs: Box::new(base), rhs: Box::new(exp) } };
                }
                return base;
            }
        };
        self.bump();
        let e = self.unary();
        self.mk(ExprKind::Unary { op, expr: Box::new(e) }, lo)
    }

    fn is_type_path(e: &Expr) -> bool {
        match &e.kind {
            ExprKind::Ident(n) => is_upper(n),
            ExprKind::SelfType => true,
            ExprKind::Field { name, base } => is_upper(&name.name) && Self::is_path(base),
            ExprKind::Index { base, .. } => Self::is_type_path(base),
            _ => false,
        }
    }

    fn is_path(e: &Expr) -> bool {
        match &e.kind {
            ExprKind::Ident(_) => true,
            ExprKind::Field { base, .. } => Self::is_path(base),
            _ => false,
        }
    }

    /// A primary expression with its calls, fields and indexes. A bare `_` argument (`add(_, 2)`) belongs to the
    /// enclosing call argument if there is one (`xs.map(add(_, 2))`); otherwise the whole chain becomes the closure.
    fn postfix(&mut self) -> Expr {
        let mut bare = vec![];
        let e = self.postfix_chain(&mut bare);
        if bare.is_empty() {
            return e;
        }
        let at = e.span.lo;
        let params = bare.into_iter().map(|name| ClosureParam { name, ty: None }).collect();
        Expr { kind: ExprKind::Closure { params, ret: None, body: Box::new(e) }, span: Span::new(at, at) }
    }

    fn postfix_chain(&mut self, bare: &mut Vec<Ident>) -> Expr {
        let lo = self.span();
        let mut e = self.primary();
        loop {
            match self.peek() {
                Tok::LParen => {
                    self.bump();
                    let (args, mut found) = self.with_struct(true, |p| p.call_args());
                    bare.append(&mut found);
                    e = self.mk(ExprKind::Call { callee: Box::new(e), args }, lo);
                }
                Tok::LBracket => {
                    self.bump();
                    let mut args = vec![];
                    self.with_struct(true, |p| {
                        while !p.at(&Tok::RBracket) && !p.at(&Tok::Eof) {
                            args.push(p.expr());
                            if !p.eat(&Tok::Comma) {
                                break;
                            }
                        }
                    });
                    let _ = self.expect(&Tok::RBracket);
                    e = self.mk(ExprKind::Index { base: Box::new(e), args }, lo);
                }
                Tok::Dot => {
                    self.bump();
                    match self.peek().clone() {
                        Tok::Int(i) => {
                            self.bump();
                            e = self.mk(ExprKind::TupleField { base: Box::new(e), index: i as u32 }, lo);
                        }
                        _ => match self.ident() {
                            Ok(name) => e = self.mk(ExprKind::Field { base: Box::new(e), name }, lo),
                            Err(()) => return e,
                        },
                    }
                }
                Tok::Question => {
                    self.bump();
                    e = self.mk(ExprKind::Try(Box::new(e)), lo);
                }
                Tok::LBrace if !self.no_struct && Self::is_type_path(&e) => {
                    let mut fields = vec![];
                    let _ = self.brace_list(|p| {
                        let name = p.ident()?;
                        let value = if p.eat(&Tok::Colon) { Some(p.expr()) } else { None };
                        fields.push(FieldInit { name, value });
                        Ok(())
                    });
                    e = self.mk(ExprKind::StructLit { ty: Box::new(e), fields }, lo);
                }
                _ => return e,
            }
        }
    }

    fn call_args(&mut self) -> (Vec<Arg>, Vec<Ident>) {
        let mut args = vec![];
        let mut bare = vec![];
        while !self.at(&Tok::RParen) && !self.at(&Tok::Eof) {
            let mode = self.param_mode();
            // `_` in an argument: `xs.map(_ * 2)` is `xs.map(|_u5| _u5 * 2)`, one parameter per `_`, in order.
            self.holes.push(Some(vec![]));
            let expr = self.expr();
            let names = self.holes.pop().flatten().unwrap_or_default();
            let expr = if names.is_empty() {
                expr
            } else if names.len() == 1 && matches!(&expr.kind, ExprKind::Ident(n) if *n == names[0].name) {
                // A bare `_` (`add(_, 2)`) stands for a parameter of the expression around this call.
                bare.push(names[0].clone());
                expr
            } else {
                let at = expr.span.lo;
                let params = names.into_iter().map(|name| ClosureParam { name, ty: None }).collect();
                Expr { kind: ExprKind::Closure { params, ret: None, body: Box::new(expr) }, span: Span::new(at, at) }
            };
            args.push(Arg { mode, expr });
            if !self.eat(&Tok::Comma) {
                break;
            }
        }
        let _ = self.expect(&Tok::RParen);
        // Inside another call's argument those parameters belong to that argument.
        if let Some(Some(frame)) = self.holes.last_mut() {
            frame.append(&mut bare);
        }
        (args, bare)
    }

    fn primary(&mut self) -> Expr {
        let lo = self.span();
        let tok = self.peek().clone();
        match tok {
            Tok::Int(v) => {
                self.bump();
                self.mk(ExprKind::Int(v), lo)
            }
            Tok::Float(v) => {
                self.bump();
                self.mk(ExprKind::Float(v), lo)
            }
            Tok::Char(c) => {
                self.bump();
                self.mk(ExprKind::Char(c), lo)
            }
            Tok::True | Tok::False => {
                self.bump();
                self.mk(ExprKind::Bool(tok == Tok::True), lo)
            }
            Tok::Str(pieces) => {
                self.bump();
                let parts = pieces
                    .into_iter()
                    .map(|p| match p {
                        StrPiece::Lit(s) => StrPart::Lit(s),
                        StrPiece::Expr(sp) => StrPart::Expr(parse_sub_expr(self.file, sp, self.diags, &mut self.holes)),
                    })
                    .collect();
                self.mk(ExprKind::Str(parts), lo)
            }
            Tok::Ident(name) if name == "_" => {
                self.bump();
                if let Some(Some(names)) = self.holes.last_mut() {
                    let id = Ident { name: format!("_u{}", lo.lo), span: lo };
                    names.push(id.clone());
                    return Expr { kind: ExprKind::Ident(id.name), span: lo };
                }
                self.diags.push(
                    Diag::error("E0113", lo, "`_` can only stand for a closure parameter inside a call argument")
                        .note("write `xs.map(_ * 2)` or name the parameter: `xs.map(|x| x * 2)`; in a pattern `_` ignores a value"),
                );
                Expr { kind: ExprKind::Error, span: lo }
            }
            Tok::Ident(name) => {
                self.bump();
                self.mk(ExprKind::Ident(name), lo)
            }
            Tok::SelfValue => {
                self.bump();
                self.mk(ExprKind::SelfValue, lo)
            }
            Tok::SelfType => {
                self.bump();
                self.mk(ExprKind::SelfType, lo)
            }
            Tok::LParen => {
                self.bump();
                if self.eat(&Tok::RParen) {
                    return self.mk(ExprKind::Unit, lo);
                }
                let first = self.with_struct(true, |p| p.expr());
                if self.at(&Tok::Comma) {
                    let mut items = vec![first];
                    while self.eat(&Tok::Comma) {
                        if self.at(&Tok::RParen) {
                            break;
                        }
                        items.push(self.with_struct(true, |p| p.expr()));
                    }
                    let _ = self.expect(&Tok::RParen);
                    return self.mk(ExprKind::Tuple(items), lo);
                }
                let _ = self.expect(&Tok::RParen);
                Expr { kind: first.kind, span: lo.to(self.prev_span()) }
            }
            Tok::LBracket => {
                self.bump();
                let mut items = vec![];
                self.with_struct(true, |p| {
                    while !p.at(&Tok::RBracket) && !p.at(&Tok::Eof) {
                        items.push(p.expr());
                        if !p.eat(&Tok::Comma) {
                            break;
                        }
                    }
                });
                let _ = self.expect(&Tok::RBracket);
                self.mk(ExprKind::List(items), lo)
            }
            Tok::LBrace => match self.block() {
                Ok(b) => self.mk(ExprKind::Block(b), lo),
                Err(()) => self.err_expr(),
            },
            Tok::If => self.if_expr(),
            Tok::Match => self.match_expr(),
            Tok::For => {
                self.bump();
                let r = (|| -> PResult<ExprKind> {
                    let pat = self.pat()?;
                    self.expect(&Tok::In)?;
                    let iter = Box::new(self.with_struct(false, |p| p.expr()));
                    let body = self.block()?;
                    Ok(ExprKind::For { pat, iter, body })
                })();
                match r {
                    Ok(k) => self.mk(k, lo),
                    Err(()) => self.err_expr(),
                }
            }
            Tok::While => {
                self.bump();
                let cond = Box::new(self.with_struct(false, |p| p.expr()));
                match self.block() {
                    Ok(body) => self.mk(ExprKind::While { cond, body }, lo),
                    Err(()) => self.err_expr(),
                }
            }
            Tok::Loop => {
                self.bump();
                match self.block() {
                    Ok(b) => self.mk(ExprKind::Loop(b), lo),
                    Err(()) => self.err_expr(),
                }
            }
            Tok::Return | Tok::Break => {
                self.bump();
                let val = if self.starts_expr() { Some(Box::new(self.expr())) } else { None };
                let kind = if tok == Tok::Return { ExprKind::Return(val) } else { ExprKind::Break(val) };
                self.mk(kind, lo)
            }
            Tok::Continue => {
                self.bump();
                self.mk(ExprKind::Continue, lo)
            }
            Tok::Pipe => self.closure(),
            Tok::Comptime => {
                self.bump();
                let e = self.expr();
                self.mk(ExprKind::Comptime(Box::new(e)), lo)
            }
            Tok::Unsafe => {
                self.bump();
                match self.block() {
                    Ok(b) => self.mk(ExprKind::Unsafe(b), lo),
                    Err(()) => self.err_expr(),
                }
            }
            Tok::With => {
                self.bump();
                let r = (|| -> PResult<ExprKind> {
                    let name = self.ident()?;
                    self.expect(&Tok::Eq)?;
                    let value = Box::new(self.with_struct(false, |p| p.expr()));
                    let body = self.block()?;
                    Ok(ExprKind::With { name, value, body })
                })();
                match r {
                    Ok(k) => self.mk(k, lo),
                    Err(()) => self.err_expr(),
                }
            }
            t => {
                let sp = self.span();
                self.error("E0100", sp, format!("expected an expression, found {}", t.describe()));
                self.err_expr()
            }
        }
    }

    fn if_expr(&mut self) -> Expr {
        let lo = self.bump().span;
        let cond = Box::new(self.with_struct(false, |p| p.expr()));
        let then = match self.block() {
            Ok(b) => b,
            Err(()) => return self.err_expr(),
        };
        let else_ = if self.at_after_nl(&Tok::Else) {
            self.skip_nl();
            self.bump();
            if self.at(&Tok::If) {
                Some(Box::new(self.if_expr()))
            } else {
                let elo = self.span();
                match self.block() {
                    Ok(b) => Some(Box::new(self.mk(ExprKind::Block(b), elo))),
                    Err(()) => None,
                }
            }
        } else {
            None
        };
        self.mk(ExprKind::If { cond, then, else_ }, lo)
    }

    fn match_expr(&mut self) -> Expr {
        let lo = self.bump().span;
        let scrutinee = Box::new(self.with_struct(false, |p| p.expr()));
        let mut arms = vec![];
        let r = self.brace_list(|p| {
            let alo = p.span();
            let pat = p.pat()?;
            let guard = if p.eat(&Tok::If) { Some(p.expr()) } else { None };
            p.expect(&Tok::FatArrow)?;
            let blo = p.span();
            let mut body = p.expr();
            // An assignment arm, `Deposit(n) => balance += n`, is a block holding it.
            if let Some(op) = assign_op(p.peek()) {
                p.bump();
                let value = p.expr();
                let span = blo.to(p.prev_span());
                let stmt = Stmt { kind: StmtKind::Assign { op, place: body, value }, span };
                body = Expr { kind: ExprKind::Block(Block { stmts: vec![stmt], span }), span };
            }
            arms.push(Arm { pat, guard, body, span: alo.to(p.prev_span()) });
            Ok(())
        });
        if r.is_err() {
            self.recover_line();
        }
        self.mk(ExprKind::Match { scrutinee, arms }, lo)
    }

    fn closure(&mut self) -> Expr {
        let lo = self.bump().span;
        let r = (|| -> PResult<ExprKind> {
            let mut params = vec![];
            // `|(a, b), c| body` is `|_p1, c| { let (a, b) = _p1; body }`: the parameter is named after the offset of its pattern.
            let mut destructured: Vec<(Pat, Ident)> = vec![];
            while !self.at(&Tok::Pipe) {
                let (name, pat) = if self.at(&Tok::LParen) {
                    let pat = self.pat_single()?;
                    (Ident { name: format!("_p{}", pat.span.lo), span: pat.span }, Some(pat))
                } else {
                    (self.ident()?, None)
                };
                let ty = if self.eat(&Tok::Colon) { Some(self.ty()?) } else { None };
                if let Some(pat) = pat {
                    destructured.push((pat, name.clone()));
                }
                params.push(ClosureParam { name, ty });
                if !self.eat(&Tok::Comma) {
                    break;
                }
            }
            self.expect(&Tok::Pipe)?;
            let ret = if self.eat(&Tok::Arrow) {
                let t = self.ty()?;
                if !self.at(&Tok::LBrace) {
                    let sp = self.span();
                    self.error("E0112", sp, "closure with a return type needs a block body `{ ... }`");
                    return Err(());
                }
                Some(t)
            } else {
                None
            };
            self.holes.push(None);
            let mut body = self.expr();
            self.holes.pop();
            if let Some((first, _)) = destructured.first() {
                let sp = Span::new(first.span.lo, body.span.hi);
                let mut stmts: Vec<Stmt> = destructured
                    .into_iter()
                    .map(|(pat, name)| Stmt {
                        span: pat.span,
                        kind: StmtKind::Let { init: Expr { kind: ExprKind::Ident(name.name), span: name.span }, pat, ty: None },
                    })
                    .collect();
                stmts.push(Stmt { span: body.span, kind: StmtKind::Expr(body) });
                body = Expr { kind: ExprKind::Block(Block { stmts, span: sp }), span: sp };
            }
            Ok(ExprKind::Closure { params, ret, body: Box::new(body) })
        })();
        match r {
            Ok(k) => self.mk(k, lo),
            Err(()) => self.err_expr(),
        }
    }

    // ------------------------------------------------------------ patterns

    fn pat(&mut self) -> PResult<Pat> {
        let lo = self.span();
        let first = self.pat_single()?;
        if !self.at(&Tok::Pipe) {
            return Ok(first);
        }
        let mut alts = vec![first];
        while self.eat(&Tok::Pipe) {
            alts.push(self.pat_single()?);
        }
        Ok(Pat { kind: PatKind::Or(alts), span: lo.to(self.prev_span()) })
    }

    fn pat_single(&mut self) -> PResult<Pat> {
        let lo = self.span();
        let kind = match self.peek().clone() {
            Tok::Ident(n) if n == "_" => {
                self.bump();
                PatKind::Wild
            }
            Tok::Int(_) | Tok::Float(_) | Tok::Str(_) | Tok::Char(_) | Tok::True | Tok::False | Tok::Minus => {
                let e = self.unary();
                if matches!(self.peek(), Tok::DotDot | Tok::DotDotEq) {
                    let inclusive = self.bump().tok == Tok::DotDotEq;
                    let hi = self.unary();
                    PatKind::Range { lo: Box::new(e), hi: Box::new(hi), inclusive }
                } else {
                    PatKind::Lit(Box::new(e))
                }
            }
            Tok::LParen => {
                self.bump();
                let mut ps = vec![];
                while !self.at(&Tok::RParen) {
                    ps.push(self.pat()?);
                    if !self.eat(&Tok::Comma) {
                        break;
                    }
                }
                self.expect(&Tok::RParen)?;
                PatKind::Tuple(ps)
            }
            Tok::Ident(_) | Tok::SelfType => {
                let path = if self.at(&Tok::SelfType) {
                    let span = self.bump().span;
                    let mut p = vec![Ident { name: "Self".into(), span }];
                    while self.eat(&Tok::Dot) {
                        p.push(self.ident()?);
                    }
                    p
                } else {
                    self.path_idents()?
                };
                if self.eat(&Tok::LParen) {
                    let mut args = vec![];
                    while !self.at(&Tok::RParen) {
                        args.push(self.pat()?);
                        if !self.eat(&Tok::Comma) {
                            break;
                        }
                    }
                    self.expect(&Tok::RParen)?;
                    PatKind::Variant { path, args }
                } else if self.at(&Tok::LBrace) && is_upper(&path.last().unwrap().name) {
                    let mut fields = vec![];
                    let mut rest = false;
                    self.brace_list(|p| {
                        if p.eat(&Tok::DotDot) {
                            rest = true;
                            return Ok(());
                        }
                        let name = p.ident()?;
                        let sub = if p.eat(&Tok::Colon) { Some(p.pat()?) } else { None };
                        fields.push((name, sub));
                        Ok(())
                    })?;
                    PatKind::Struct { path, fields, rest }
                } else if path.len() == 1 && !is_upper(&path[0].name) && path[0].name != "none" {
                    PatKind::Bind(path.into_iter().next().unwrap())
                } else {
                    PatKind::Path(path)
                }
            }
            t => {
                let sp = self.span();
                self.error("E0109", sp, format!("expected a pattern, found {}", t.describe()));
                return Err(());
            }
        };
        Ok(Pat { kind, span: lo.to(self.prev_span()) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok(src: &str) -> Module {
        let f = SourceFile::new("t.sq", src);
        let mut d = vec![];
        let m = parse(&f, &mut d);
        assert!(d.is_empty(), "{}", crate::diag::render_human(&d, &f));
        m
    }

    fn errs(src: &str) -> Vec<&'static str> {
        let f = SourceFile::new("t.sq", src);
        let mut d = vec![];
        parse(&f, &mut d);
        d.iter().map(|d| d.code).collect()
    }

    /// The tail expression of `fn f() { <src> }` printed with explicit parentheses.
    fn shape(src: &str) -> String {
        fn show(e: &Expr) -> String {
            match &e.kind {
                ExprKind::Int(n) => n.to_string(),
                ExprKind::Ident(n) => n.clone(),
                ExprKind::Unary { expr, .. } => format!("(-{})", show(expr)),
                ExprKind::Binary { op, lhs, rhs } => format!("({} {op:?} {})", show(lhs), show(rhs)),
                _ => "?".into(),
            }
        }
        let m = ok(&format!("fn f() {{
    {src}
}}
"));
        let ItemKind::Fn(f) = &m.items[0].kind else { panic!() };
        let StmtKind::Expr(e) = &f.body.as_ref().unwrap().stmts[0].kind else { panic!() };
        show(e)
    }

    #[test]
    fn power_binds_tighter_than_unary_minus_and_nests_to_the_right() {
        assert_eq!(shape("-2 ** 2"), "(-(2 Pow 2))");
        assert_eq!(shape("2 ** -1"), "(2 Pow (-1))");
        assert_eq!(shape("a ** b ** c"), "(a Pow (b Pow c))");
        assert_eq!(shape("a * b ** 2 + 1"), "((a Mul (b Pow 2)) Add 1)");
        assert_eq!(shape("a ** 2 ** -b * 3"), "((a Pow (2 Pow (-b))) Mul 3)");
    }

    #[test]
    fn function_with_contracts() {
        let m = ok("pub fn f(x: Int) -> Res[Int, Str] !io\n    requires x > 0\n    ensures |r| true\n{\n    ok(x)\n}\n");
        let ItemKind::Fn(f) = &m.items[0].kind else { panic!() };
        assert_eq!(f.requires.len(), 1);
        assert_eq!(f.ensures.len(), 1);
        assert_eq!(f.effects[0].name, "io");
    }

    #[test]
    fn struct_literal_not_in_if_head() {
        ok("fn f(x: Bool) -> Int {\n    if x { 1 } else { 2 }\n}\n");
        ok("fn f() -> P {\n    P { x: 1, y: 2 }\n}\n");
    }

    #[test]
    fn else_on_next_line() {
        ok("fn f(x: Bool) -> Int {\n    if x {\n        1\n    }\n    else {\n        2\n    }\n}\n");
    }

    #[test]
    fn match_arms() {
        ok("fn f(s: Shape) -> Float {\n    match s {\n        Circle(r) => r * r\n        Rect { w, h } => w * h\n        _ => 0.0\n    }\n}\n");
    }

    #[test]
    fn chained_comparison_is_error() {
        assert_eq!(errs("fn f() -> Bool {\n    1 < 2 < 3\n}\n"), vec!["E0104"]);
    }

    #[test]
    fn recovery_reports_multiple_errors() {
        let e = errs("fn a() -> Int {\n    let = 1\n}\nfn b() -> Int {\n    let x 2\n}\n");
        assert_eq!(e.len(), 2, "{e:?}");
    }
}

fn assign_op(t: &Tok) -> Option<AssignOp> {
    Some(match t {
        Tok::Eq => AssignOp::Set,
        Tok::PlusEq => AssignOp::Add,
        Tok::MinusEq => AssignOp::Sub,
        Tok::StarEq => AssignOp::Mul,
        Tok::SlashEq => AssignOp::Div,
        Tok::PercentEq => AssignOp::Rem,
        _ => return None,
    })
}
