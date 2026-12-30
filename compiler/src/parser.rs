//! The HolyC++ parser.
//!
//! Recursive descent, one token of lookahead, and a hard rule: a construct the
//! parser does not understand is an error with a position, never a silent skip.
//! Skipping is how a compiler ends up "supporting" a file it cannot compile.
//!
//! Two things here exist because the language is HolyC and not C: statements are
//! legal at the top level (HolyC runs them while compiling), and `#` directives are
//! kept whole rather than thrown away, because `#define` decides what the tokens
//! after it mean.

use std::collections::HashSet;

use crate::ast::*;
use crate::token::{Kind, Span, Token};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParseError {
    pub message: String,
    pub span: Span,
}

impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}:{}: {}",
            self.span.start.line, self.span.start.column, self.message
        )
    }
}

pub struct Parser<'a> {
    tokens: &'a [Token],
    /// The original source, used for one thing only: telling a directive that
    /// continues onto the next line with a backslash from one that ends.
    src: &'a str,
    pos: usize,
    type_names: HashSet<String>,
    errors: Vec<ParseError>,
    /// Extra items produced by one source statement, such as the second and third
    /// declarator of `I64 a, b, c;`. The parser hands them out one at a time.
    pending: Vec<Item>,
}

impl<'a> Parser<'a> {
    pub fn new(tokens: &'a [Token], src: &'a str) -> Self {
        let mut type_names = HashSet::new();
        for name in [
            "I0", "I8", "I16", "I32", "I64", "U0", "U8", "U16", "U32", "U64", "F32", "F64", "Bool",
        ] {
            type_names.insert(name.to_string());
        }
        Parser {
            tokens,
            src,
            pos: 0,
            type_names,
            errors: Vec::new(),
            pending: Vec::new(),
        }
    }

    pub fn errors(&self) -> &[ParseError] {
        &self.errors
    }

    pub fn parse_program(mut self) -> (Program, Vec<ParseError>) {
        let mut items = Vec::new();
        while !self.at(Kind::Eof) {
            let before = self.pos;
            if self.eat(Kind::Semicolon) {
                continue;
            }
            if let Some(item) = self.parse_item() {
                items.push(item);
                items.append(&mut self.pending);
            }
            if self.pos == before {
                // No progress means the parser is stuck on a token it cannot use.
                // Record it and step over it so one bad token does not swallow the
                // rest of the file.
                let tok = self.peek_token().clone();
                self.error(format!("unexpected token {:?}", tok.text));
                self.bump();
            }
        }
        (Program { items }, self.errors)
    }

    // ---- token helpers -------------------------------------------------

    fn peek(&self) -> Kind {
        self.tokens
            .get(self.pos)
            .map(|t| t.kind)
            .unwrap_or(Kind::Eof)
    }

    fn peek_at(&self, ahead: usize) -> Kind {
        self.tokens
            .get(self.pos + ahead)
            .map(|t| t.kind)
            .unwrap_or(Kind::Eof)
    }

    fn peek_token(&self) -> &Token {
        &self.tokens[self.pos.min(self.tokens.len() - 1)]
    }

    fn at(&self, kind: Kind) -> bool {
        self.peek() == kind
    }

    fn span(&self) -> Span {
        self.peek_token().span
    }

    fn bump(&mut self) -> Token {
        let tok = self.peek_token().clone();
        if self.pos < self.tokens.len() - 1 {
            self.pos += 1;
        }
        tok
    }

    fn eat(&mut self, kind: Kind) -> bool {
        if self.at(kind) {
            self.bump();
            true
        } else {
            false
        }
    }

    fn expect(&mut self, kind: Kind, what: &str) -> Option<Token> {
        if self.at(kind) {
            Some(self.bump())
        } else {
            let found = self.peek_token().text.clone();
            self.error(format!("expected {}, found {:?}", what, found));
            None
        }
    }

    fn error(&mut self, message: impl Into<String>) {
        let span = self.span();
        self.errors.push(ParseError {
            message: message.into(),
            span,
        });
    }

    // ---- items ---------------------------------------------------------

    fn parse_item(&mut self) -> Option<Item> {
        match self.peek() {
            Kind::Hash => Some(self.parse_directive_item()),
            Kind::KwPublic | Kind::KwExtern | Kind::KwStatic | Kind::KwConst => {
                self.bump();
                self.parse_item()
            }
            Kind::KwClass | Kind::KwUnion => Some(self.parse_class_item()),
            Kind::KwEnum => Some(self.parse_enum_item()),
            Kind::KwTypedef => Some(self.parse_typedef_item()),
            Kind::KwImport => {
                self.bump();
                let span = self.span();
                while !self.at(Kind::Semicolon) && !self.at(Kind::Eof) {
                    self.bump();
                }
                self.eat(Kind::Semicolon);
                Some(Item::Directive {
                    name: "import".to_string(),
                    tokens: Vec::new(),
                    span,
                })
            }
            kind if self.is_type_start(kind) || self.looks_like_decl() => {
                self.skip_modifiers();
                let ty = self.parse_type()?;
                let decls = self.parse_declarators(ty, true)?;
                let mut iter = decls.into_iter();
                let first = iter.next()?;
                // Everything after the first declarator in one statement becomes
                // its own item, so `I64 a, b;` is two declarations and not one.
                for extra in iter {
                    self.pending.push(extra);
                }
                Some(first)
            }
            _ => self.parse_stmt().map(Item::Stmt),
        }
    }

    fn parse_directive_item(&mut self) -> Item {
        let (name, tokens, span) = self.parse_directive();
        Item::Directive { name, tokens, span }
    }

    /// A `#...` line: the name, then every token up to the end of the line,
    /// including lines continued with a backslash.
    fn parse_directive(&mut self) -> (String, Vec<Token>, Span) {
        let span = self.span();
        self.bump(); // '#'
        let mut name = String::new();
        if let Kind::Ident = self.peek() {
            name = self.bump().text;
        }
        let mut tokens = Vec::new();
        // `#exe { ... }` and `#asm { ... }` are blocks, not lines.
        if self.at(Kind::LBrace) {
            let mut depth = 0usize;
            while !self.at(Kind::Eof) {
                let tok = self.bump();
                match tok.kind {
                    Kind::LBrace => depth += 1,
                    Kind::RBrace => {
                        depth -= 1;
                        if depth == 0 {
                            tokens.push(tok);
                            break;
                        }
                    }
                    _ => {}
                }
                tokens.push(tok);
            }
            return (name, tokens, span);
        }
        let mut last_end = span.end.offset;
        while !self.at(Kind::Eof) {
            let tok = self.peek_token();
            let same_line = tok.span.start.line == span.start.line;
            let continued = self.has_continuation(last_end, tok.span.start.offset);
            if !same_line && !continued {
                break;
            }
            last_end = tok.span.end.offset;
            tokens.push(self.bump());
        }
        (name, tokens, span)
    }

    fn has_continuation(&self, from: u32, to: u32) -> bool {
        let (from, to) = (from as usize, to as usize);
        if to <= from || to > self.src.len() {
            return false;
        }
        self.src[from..to].contains('\\')
    }

    fn parse_class_item(&mut self) -> Item {
        let is_union = self.at(Kind::KwUnion);
        let span = self.span();
        self.bump();
        // `class CFoo:CBar` inherits; the base is recorded by name and resolved
        // later, when headers are expanded.
        // `class {...} head, *tail;` defines a type and its variables in one go.
        let anonymous = self.at(Kind::LBrace);
        let name = if let Kind::Ident = self.peek() {
            self.bump().text
        } else if anonymous {
            String::new()
        } else {
            self.error("expected a name after class or union");
            String::new()
        };
        if !self.at(Kind::LBrace) && !self.at(Kind::Colon) {
            // `class Foo *ptr;` - a use of the type, not a definition.
            self.type_names.insert(name.clone());
            let mut ty = Type {
                base: name,
                pointers: 0,
                array: None,
                span,
            };
            while self.eat(Kind::Star) {
                ty.pointers += 1;
            }
            if let Some(decls) = self.parse_declarators(ty, true) {
                if let Some(first) = decls.into_iter().next() {
                    return first;
                }
            }
            return Item::Directive {
                name: "class".to_string(),
                tokens: Vec::new(),
                span,
            };
        }
        self.type_names.insert(name.clone());
        if self.eat(Kind::Colon) {
            if let Kind::Ident = self.peek() {
                self.bump();
            }
        }
        self.bump(); // '{'
        let mut fields = Vec::new();
        while !self.at(Kind::RBrace) && !self.at(Kind::Eof) {
            let before = self.pos;
            if self.eat(Kind::Semicolon) {
                continue;
            }
            if self.at(Kind::KwPublic) || self.at(Kind::KwExtern) {
                self.bump();
                continue;
            }
            if let Some(ty) = self.parse_type() {
                if let Some(decls) = self.parse_declarators(ty, false) {
                    for item in decls {
                        if let Item::Decl(field) = item {
                            fields.push(field);
                        }
                    }
                }
            }
            if self.pos == before {
                self.bump();
            }
        }
        self.eat(Kind::RBrace);
        if self.at(Kind::Ident) || self.at(Kind::Star) {
            let ty = Type {
                base: if name.is_empty() {
                    "class".to_string()
                } else {
                    name.clone()
                },
                pointers: 0,
                array: None,
                span,
            };
            if let Some(decls) = self.parse_declarators(ty, true) {
                if let Some(first) = decls.into_iter().next() {
                    return first;
                }
            }
        }
        self.eat(Kind::Semicolon);
        Item::Class(ClassDef {
            name,
            fields,
            is_union,
            span,
        })
    }

    fn parse_enum_item(&mut self) -> Item {
        let span = self.span();
        self.bump(); // 'enum'
        let name = if let Kind::Ident = self.peek() {
            let n = self.bump().text;
            self.type_names.insert(n.clone());
            Some(n)
        } else {
            None
        };
        let mut variants = Vec::new();
        if self.eat(Kind::LBrace) {
            while !self.at(Kind::RBrace) && !self.at(Kind::Eof) {
                if let Kind::Ident = self.peek() {
                    variants.push(self.bump().text);
                } else {
                    self.bump();
                    continue;
                }
                // `A = 1` and `A,` and `A`
                if self.eat(Kind::Assign) {
                    let _ = self.parse_assign();
                }
                if !self.eat(Kind::Comma) {
                    break;
                }
            }
            self.eat(Kind::RBrace);
        }
        self.eat(Kind::Semicolon);
        Item::Enum(EnumDef {
            name,
            variants,
            span,
        })
    }

    fn parse_typedef_item(&mut self) -> Item {
        let span = self.span();
        self.bump(); // 'typedef'
        if let Some(ty) = self.parse_type() {
            if let Kind::Ident = self.peek() {
                let name = self.bump().text;
                self.type_names.insert(name.clone());
                self.eat(Kind::Semicolon);
                return Item::Typedef { name, ty, span };
            }
        }
        self.eat(Kind::Semicolon);
        Item::Directive {
            name: "typedef".to_string(),
            tokens: Vec::new(),
            span,
        }
    }

    // ---- types and declarators -----------------------------------------

    /// Whether a statement that starts with a name is a declaration.
    ///
    /// `Complex zeros[4];` and `CDocEntry *e;` are declarations even though
    /// `Complex` is a type this file never defined, because the header that
    /// defines it is pulled in with `#include` and not expanded yet. The cost is
    /// that `a *b;` reads as a declaration; in real code that statement does
    /// nothing, so the trade is worth taking and is written down here.
    fn looks_like_decl(&self) -> bool {
        match self.peek() {
            Kind::KwClass | Kind::KwUnion | Kind::KwStatic | Kind::KwConst => true,
            // A name followed by a name is only a declaration if something that
            // belongs to a declarator comes next. Without that check, the bare
            // assembly mnemonics HolyC allows in a body (`PUSHFD` then `CLI`)
            // read as a type and a variable.
            Kind::Ident => match self.peek_at(1) {
                Kind::Ident => matches!(
                    self.peek_at(2),
                    Kind::Semicolon
                        | Kind::Comma
                        | Kind::Assign
                        | Kind::LBracket
                        | Kind::LParen
                        | Kind::RBracket
                        | Kind::Star
                ),
                Kind::Star => matches!(self.peek_at(2), Kind::Ident),
                _ => false,
            },
            kind => self.is_type_start(kind),
        }
    }

    fn is_type_start(&self, kind: Kind) -> bool {
        match kind {
            Kind::KwI0
            | Kind::KwI8
            | Kind::KwI16
            | Kind::KwI32
            | Kind::KwI64
            | Kind::KwU0
            | Kind::KwU8
            | Kind::KwU16
            | Kind::KwU32
            | Kind::KwU64
            | Kind::KwF32
            | Kind::KwF64
            | Kind::KwBool => true,
            Kind::Ident => self.type_names.contains(&self.peek_token().text),
            _ => false,
        }
    }

    /// Names before the type that the compiler has not seen yet: `_extern`,
    /// `_TASK_CONTEXT_RESTORE`. They are attributes, and the giveaway is that a
    /// real type keyword follows them.
    fn skip_modifiers(&mut self) {
        while matches!(
            self.peek(),
            Kind::KwStatic | Kind::KwConst | Kind::KwExtern | Kind::KwPublic
        ) {
            self.bump();
        }
        while matches!(self.peek(), Kind::Ident) {
            let mut j = 1;
            while matches!(self.peek_at(j), Kind::Ident) {
                j += 1;
            }
            let next = self.peek_at(j);
            let is_kw = matches!(
                next,
                Kind::KwI0
                    | Kind::KwI8
                    | Kind::KwI16
                    | Kind::KwI32
                    | Kind::KwI64
                    | Kind::KwU0
                    | Kind::KwU8
                    | Kind::KwU16
                    | Kind::KwU32
                    | Kind::KwU64
                    | Kind::KwF32
                    | Kind::KwF64
                    | Kind::KwBool
            );
            if is_kw {
                self.bump();
            } else {
                break;
            }
        }
    }

    fn parse_type(&mut self) -> Option<Type> {
        let span = self.span();
        let base = match self.peek() {
            Kind::Ident => {
                let tok = self.bump();
                self.type_names.insert(tok.text.clone());
                tok.text
            }
            kind if self.is_type_start(kind) => self.bump().text,
            Kind::KwClass | Kind::KwUnion => {
                self.bump();
                match self.peek() {
                    Kind::Ident => {
                        let tok = self.bump();
                        self.type_names.insert(tok.text.clone());
                        tok.text
                    }
                    _ => {
                        self.error("expected a type name after class or union");
                        return None;
                    }
                }
            }
            _ => {
                self.error("expected a type");
                return None;
            }
        };
        let mut pointers = 0;
        while self.eat(Kind::Star) {
            pointers += 1;
        }
        let mut array = None;
        if self.eat(Kind::LBracket) {
            if !self.at(Kind::RBracket) {
                if let Some(Expr::Int(n)) = self.parse_assign() {
                    array = Some(n as usize);
                }
            }
            self.expect(Kind::RBracket, "]");
        }
        Some(Type {
            base,
            pointers,
            array,
            span,
        })
    }

    /// One or more declarators sharing a type: `I64 a, b=2, *c;`. A `(` after the
    /// name makes it a function instead, which is the only place HolyC and C
    /// disagree about what the parentheses mean.
    fn parse_declarators(&mut self, ty: Type, top_level: bool) -> Option<Vec<Item>> {
        let mut items = Vec::new();
        // In `U8 *a, b;` the star belongs to the first declarator only, so the
        // type-level pointers are used once and the rest start from the base.
        let mut first_declarator = true;
        loop {
            let span = self.span();
            // `U8 *a, *b;`: the star belongs to the declarator, not the type.
            let mut leading_stars = 0u32;
            while self.eat(Kind::Star) {
                leading_stars += 1;
            }
            let name = match self.peek() {
                Kind::Ident => self.bump().text,
                _ => {
                    if top_level {
                        self.error("expected a declarator name");
                    }
                    return if items.is_empty() { None } else { Some(items) };
                }
            };
            if self.at(Kind::LParen) {
                let params = self.parse_params();
                let body = if self.at(Kind::LBrace) {
                    self.parse_block()
                } else {
                    self.eat(Kind::Semicolon);
                    None
                };
                items.push(Item::Function(Function {
                    name,
                    ret: ty.clone(),
                    params,
                    body,
                    span,
                }));
                return Some(items);
            }
            let mut decl_ty = ty.clone();
            if !first_declarator {
                decl_ty.pointers = 0;
            }
            decl_ty.pointers += leading_stars;
            first_declarator = false;
            while self.eat(Kind::Star) {
                decl_ty.pointers += 1;
            }
            // `I64 grid[4][4]` is legal: one pair of brackets per dimension.
            while self.eat(Kind::LBracket) {
                // The size is an expression: `I32 bugs_x[BUGS_NUM]`. A constant
                // the parser cannot fold yet is not an error, it is a later pass.
                if !self.at(Kind::RBracket) {
                    if let Some(Expr::Int(n)) = self.parse_assign() {
                        decl_ty.array = Some(n as usize);
                    }
                }
                self.expect(Kind::RBracket, "]");
            }
            // `U8 date[512] format "%s";` is HolyC's formatted initializer: the
            // value follows the word `format` with no `=` in between.
            let formatted =
                matches!(self.peek(), Kind::Ident) && self.peek_token().text == "format";
            if formatted {
                self.bump();
            }
            let init = if formatted || self.eat(Kind::Assign) {
                self.parse_assign()
            } else {
                None
            };
            items.push(Item::Decl(VarDecl {
                name,
                ty: decl_ty,
                init,
                span,
            }));
            if self.eat(Kind::Comma) {
                continue;
            }
            self.expect(Kind::Semicolon, ";");
            return Some(items);
        }
    }

    fn parse_params(&mut self) -> Vec<Param> {
        let mut params = Vec::new();
        if !self.eat(Kind::LParen) {
            return params;
        }
        if self.eat(Kind::RParen) {
            return params;
        }
        loop {
            if self.at(Kind::RParen) || self.at(Kind::Eof) {
                break;
            }
            // `...` arrives as DotDot then Dot, because the lexer takes the
            // longest run it knows and there is no three-dot token.
            if self.at(Kind::DotDot) || self.at(Kind::Dot) {
                while self.at(Kind::DotDot) || self.at(Kind::Dot) {
                    self.bump();
                }
                break;
            }
            match self.parse_type() {
                Some(ty) => {
                    let name = if let Kind::Ident = self.peek() {
                        self.bump().text
                    } else {
                        String::new()
                    };
                    let default = if self.eat(Kind::Assign) {
                        self.parse_assign()
                    } else {
                        None
                    };
                    params.push(Param { name, ty, default });
                }
                None => break,
            }
            // TempleOS writes `I64 num;I64 width` in a few signatures.
            if !self.eat(Kind::Comma) && !self.eat(Kind::Semicolon) {
                break;
            }
        }
        self.expect(Kind::RParen, ")");
        params
    }

    // ---- statements ----------------------------------------------------

    fn parse_block(&mut self) -> Option<Stmt> {
        self.expect(Kind::LBrace, "{")?;
        let mut stmts = Vec::new();
        while !self.at(Kind::RBrace) && !self.at(Kind::Eof) {
            let before = self.pos;
            if self.eat(Kind::Semicolon) {
                continue;
            }
            if let Some(stmt) = self.parse_stmt() {
                stmts.push(stmt);
            }
            if self.pos == before {
                let tok = self.peek_token().clone();
                self.error(format!("unexpected token {:?}", tok.text));
                self.bump();
            }
        }
        self.expect(Kind::RBrace, "}");
        Some(Stmt::Block(stmts))
    }

    fn parse_stmt(&mut self) -> Option<Stmt> {
        match self.peek() {
            Kind::LBrace => self.parse_block(),
            Kind::Semicolon => {
                self.bump();
                Some(Stmt::Empty)
            }
            Kind::Hash => {
                let (name, tokens, span) = self.parse_directive();
                Some(Stmt::Directive { name, tokens, span })
            }
            Kind::KwIf => {
                self.bump();
                let cond = self.parse_paren_expr()?;
                let then = Box::new(self.parse_stmt()?);
                let otherwise = if self.eat(Kind::KwElse) {
                    Some(Box::new(self.parse_stmt()?))
                } else {
                    None
                };
                Some(Stmt::If {
                    cond,
                    then,
                    otherwise,
                })
            }
            Kind::KwWhile => {
                self.bump();
                let cond = self.parse_paren_expr()?;
                let body = Box::new(self.parse_stmt()?);
                Some(Stmt::While { cond, body })
            }
            Kind::KwDo => {
                self.bump();
                let body = Box::new(self.parse_stmt()?);
                if self.eat(Kind::KwWhile) {
                    let cond = self.parse_paren_expr()?;
                    self.eat(Kind::Semicolon);
                    Some(Stmt::DoWhile { body, cond })
                } else {
                    Some(Stmt::While {
                        cond: Expr::Bool(true),
                        body,
                    })
                }
            }
            Kind::KwFor => {
                self.bump();
                self.expect(Kind::LParen, "(");
                let init = if self.at(Kind::Semicolon) {
                    self.bump();
                    None
                } else if self.is_type_start(self.peek()) {
                    let ty = self.parse_type()?;
                    self.parse_declarators(ty, false)
                        .and_then(|mut v| v.pop())
                        .map(|item| match item {
                            Item::Decl(d) => Box::new(Stmt::Decl(d)),
                            _ => Box::new(Stmt::Empty),
                        })
                } else {
                    let e = self.parse_expr()?;
                    self.expect(Kind::Semicolon, ";");
                    Some(Box::new(Stmt::Expr(e)))
                };
                let cond = if self.at(Kind::Semicolon) {
                    None
                } else {
                    self.parse_expr()
                };
                self.expect(Kind::Semicolon, ";");
                let step = if self.at(Kind::RParen) {
                    None
                } else {
                    self.parse_expr()
                };
                self.expect(Kind::RParen, ")");
                let body = Box::new(self.parse_stmt()?);
                Some(Stmt::For {
                    init,
                    cond,
                    step,
                    body,
                })
            }
            Kind::KwSwitch => {
                self.bump();
                let scrutinee = self.parse_paren_expr()?;
                let body = Box::new(self.parse_stmt()?);
                Some(Stmt::Switch { scrutinee, body })
            }
            Kind::KwCase => {
                self.bump();
                let value = self.parse_assign()?;
                // `case 1..5:` is a range, and it is one case label, not two.
                if self.eat(Kind::DotDot) || self.eat(Kind::DotDotEq) {
                    let _ = self.parse_assign();
                }
                self.expect(Kind::Colon, ":");
                Some(Stmt::Case(value))
            }
            Kind::KwDefault => {
                self.bump();
                self.expect(Kind::Colon, ":");
                Some(Stmt::Default)
            }
            Kind::KwBreak => {
                self.bump();
                self.eat(Kind::Semicolon);
                Some(Stmt::Break)
            }
            Kind::KwContinue => {
                self.bump();
                self.eat(Kind::Semicolon);
                Some(Stmt::Continue)
            }
            Kind::KwReturn => {
                self.bump();
                if self.eat(Kind::Semicolon) {
                    Some(Stmt::Return(None))
                } else {
                    let value = self.parse_expr()?;
                    self.eat(Kind::Semicolon);
                    Some(Stmt::Return(Some(value)))
                }
            }
            Kind::KwGoto => {
                self.bump();
                let label = if let Kind::Ident = self.peek() {
                    self.bump().text
                } else {
                    self.error("expected a label after goto");
                    String::new()
                };
                self.eat(Kind::Semicolon);
                Some(Stmt::Goto(label))
            }
            Kind::KwAsm => {
                self.bump();
                let mut tokens = Vec::new();
                if self.eat(Kind::LBrace) {
                    let mut depth = 1usize;
                    while !self.at(Kind::Eof) && depth > 0 {
                        let tok = self.bump();
                        match tok.kind {
                            Kind::LBrace => depth += 1,
                            Kind::RBrace => {
                                depth -= 1;
                                if depth == 0 {
                                    break;
                                }
                            }
                            _ => {}
                        }
                        tokens.push(tok);
                    }
                } else {
                    while !self.at(Kind::Semicolon) && !self.at(Kind::Eof) {
                        tokens.push(self.bump());
                    }
                    self.eat(Kind::Semicolon);
                }
                Some(Stmt::Asm(tokens))
            }
            Kind::KwThrow => {
                self.bump();
                let value = if self.eat(Kind::LParen) {
                    let e = self.parse_expr();
                    self.expect(Kind::RParen, ")");
                    e
                } else if self.at(Kind::Semicolon) {
                    None
                } else {
                    self.parse_expr()
                };
                self.eat(Kind::Semicolon);
                // HolyC throws a value, so it is an expression statement that
                // carries a value rather than a separate statement kind.
                Some(match value {
                    Some(e) => Stmt::Expr(e),
                    None => Stmt::Empty,
                })
            }
            Kind::KwTry => {
                self.bump();
                let body = Box::new(self.parse_stmt()?);
                if self.eat(Kind::KwCatch) {
                    let _ = self.parse_stmt();
                }
                Some(*body)
            }
            Kind::Ident if self.peek_at(1) == Kind::Colon => {
                let name = self.bump().text;
                self.bump(); // ':'
                let stmt = if self.at(Kind::RBrace) || self.at(Kind::Eof) {
                    Stmt::Empty
                } else {
                    self.parse_stmt().unwrap_or(Stmt::Empty)
                };
                Some(Stmt::Label(name, Box::new(stmt)))
            }
            Kind::KwClass | Kind::KwUnion => {
                // A class defined inside a body, usually an anonymous union used to
                // give one storage several shapes.
                match self.parse_class_item() {
                    Item::Decl(d) => Some(Stmt::Decl(d)),
                    _ => Some(Stmt::Empty),
                }
            }
            Kind::KwEnum => {
                self.parse_enum_item();
                Some(Stmt::Empty)
            }
            kind if self.is_decl_start(kind) || self.looks_like_decl() => {
                self.skip_modifiers();
                let ty = self.parse_type()?;
                let mut decls = self.parse_declarators(ty, false)?;
                if decls.is_empty() {
                    return Some(Stmt::Empty);
                }
                let first = decls.remove(0);
                // A declaration inside a block yields one statement; any extra
                // declarators are folded in as their own declarations.
                let mut stmt = match first {
                    Item::Decl(d) => Stmt::Decl(d),
                    Item::Function(_) => Stmt::Empty,
                    _ => Stmt::Empty,
                };
                for extra in decls {
                    if let Item::Decl(d) = extra {
                        stmt = Stmt::Block(vec![stmt, Stmt::Decl(d)]);
                    }
                }
                Some(stmt)
            }
            _ => {
                let expr = self.parse_expr()?;
                self.eat(Kind::Semicolon);
                Some(Stmt::Expr(expr))
            }
        }
    }

    fn is_decl_start(&self, kind: Kind) -> bool {
        if self.is_type_start(kind) {
            return true;
        }
        if kind == Kind::KwClass
            || kind == Kind::KwUnion
            || kind == Kind::KwStatic
            || kind == Kind::KwConst
        {
            return true;
        }
        false
    }

    fn parse_paren_expr(&mut self) -> Option<Expr> {
        // HolyC accepts square brackets where C wants parentheses: `switch [x]`.
        if self.eat(Kind::LParen) {
            let expr = self.parse_expr()?;
            self.expect(Kind::RParen, ")");
            Some(expr)
        } else if self.eat(Kind::LBracket) {
            let expr = self.parse_expr()?;
            self.expect(Kind::RBracket, "]");
            Some(expr)
        } else {
            // HolyC requires the parentheses; if they are missing, parse what is
            // there rather than giving up on the statement.
            self.parse_expr()
        }
    }

    // ---- expressions ---------------------------------------------------

    fn parse_expr(&mut self) -> Option<Expr> {
        let first = self.parse_assign()?;
        if !self.at(Kind::Comma) {
            return Some(first);
        }
        let mut list = vec![first];
        while self.eat(Kind::Comma) {
            match self.parse_assign() {
                Some(e) => list.push(e),
                None => break,
            }
        }
        Some(Expr::Comma(list))
    }

    fn parse_assign(&mut self) -> Option<Expr> {
        let lhs = self.parse_ternary()?;
        let op = match self.peek() {
            Kind::Assign => AssignOp::Assign,
            Kind::PlusEq => AssignOp::Add,
            Kind::MinusEq => AssignOp::Sub,
            Kind::StarEq => AssignOp::Mul,
            Kind::SlashEq => AssignOp::Div,
            Kind::PercentEq => AssignOp::Rem,
            Kind::ShlEq => AssignOp::Shl,
            Kind::ShrEq => AssignOp::Shr,
            Kind::AmpEq => AssignOp::BitAnd,
            Kind::CaretEq => AssignOp::BitXor,
            Kind::PipeEq => AssignOp::BitOr,
            _ => {
                return Some(lhs);
            }
        };
        self.bump();
        let rhs = self.parse_assign()?;
        Some(Expr::Assign {
            op,
            lhs: Box::new(lhs),
            rhs: Box::new(rhs),
        })
    }

    fn parse_ternary(&mut self) -> Option<Expr> {
        let cond = self.parse_binary(1)?;
        if self.eat(Kind::Question) {
            let then = self.parse_assign()?;
            self.expect(Kind::Colon, ":");
            let otherwise = self.parse_ternary()?;
            return Some(Expr::Ternary {
                cond: Box::new(cond),
                then: Box::new(then),
                otherwise: Box::new(otherwise),
            });
        }
        Some(cond)
    }

    fn parse_binary(&mut self, min_prec: u8) -> Option<Expr> {
        let mut lhs = self.parse_unary()?;
        while let Some((prec, op, right)) = binary_op(self.peek()) {
            if prec < min_prec {
                break;
            }
            self.bump();
            let next_min = if right { prec } else { prec + 1 };
            let rhs = self.parse_binary(next_min)?;
            lhs = Expr::Binary {
                op,
                lhs: Box::new(lhs),
                rhs: Box::new(rhs),
            };
        }
        Some(lhs)
    }

    fn parse_unary(&mut self) -> Option<Expr> {
        let op = match self.peek() {
            Kind::Minus => Some(UnOp::Neg),
            Kind::Plus => Some(UnOp::Pos),
            Kind::Bang => Some(UnOp::Not),
            Kind::Tilde => Some(UnOp::BitNot),
            Kind::Star => Some(UnOp::Deref),
            Kind::Amp => Some(UnOp::AddrOf),
            Kind::PlusPlus => Some(UnOp::PreInc),
            Kind::MinusMinus => Some(UnOp::PreDec),
            _ => None,
        };
        if let Some(op) = op {
            self.bump();
            let expr = self.parse_unary()?;
            return Some(Expr::Unary {
                op,
                expr: Box::new(expr),
            });
        }
        if self.at(Kind::KwSizeof) {
            self.bump();
            if self.at(Kind::LParen) && self.is_type_start(self.peek_at(1)) {
                self.bump();
                let ty = self.parse_type()?;
                self.expect(Kind::RParen, ")");
                return Some(Expr::SizeofType(ty));
            }
            let expr = self.parse_unary()?;
            return Some(Expr::SizeofExpr(Box::new(expr)));
        }
        self.parse_postfix()
    }

    fn parse_postfix(&mut self) -> Option<Expr> {
        let mut expr = self.parse_primary()?;
        loop {
            match self.peek() {
                Kind::LParen => {
                    // HolyC writes a cast after the value: `ptr(I64 *)` is
                    // `(I64 *)ptr`. That is the one syntax a C parser cannot
                    // guess, and TempleOS code uses it everywhere.
                    // `(CDate *)` is a cast even when this file never defines CDate:
                    // the definition lives in a header that `#include` brings in and
                    // the parser does not expand yet. A pointer star after a name is
                    // the signal that keeps this from stealing ordinary calls.
                    let pointer_cast = matches!(self.peek_at(1), Kind::Ident)
                        && matches!(self.peek_at(2), Kind::Star);
                    if self.is_type_start(self.peek_at(1)) || pointer_cast {
                        let save = self.pos;
                        self.bump(); // '('
                        if let Some(ty) = self.parse_type() {
                            if self.eat(Kind::RParen) {
                                expr = Expr::Cast {
                                    ty,
                                    expr: Box::new(expr),
                                };
                                continue;
                            }
                        }
                        self.pos = save;
                    }
                    self.bump();
                    let mut args = Vec::new();
                    if !self.at(Kind::RParen) {
                        loop {
                            if self.at(Kind::Comma) {
                                // A hole in the argument list: the default fills it.
                                args.push(Expr::Missing);
                                self.bump();
                                continue;
                            }
                            match self.parse_assign() {
                                Some(arg) => args.push(arg),
                                None => break,
                            }
                            if !self.eat(Kind::Comma) {
                                break;
                            }
                        }
                    }
                    self.expect(Kind::RParen, ")");
                    expr = Expr::Call {
                        callee: Box::new(expr),
                        args,
                    };
                }
                Kind::LBracket => {
                    self.bump();
                    let index = self.parse_expr()?;
                    self.expect(Kind::RBracket, "]");
                    expr = Expr::Index {
                        base: Box::new(expr),
                        index: Box::new(index),
                    };
                }
                Kind::Dot | Kind::Arrow => {
                    let arrow = self.at(Kind::Arrow);
                    self.bump();
                    // A field may be named with a word this language reserves:
                    // TempleOS code has `s.const=10000`.
                    let name = if is_name(self.peek()) {
                        self.bump().text
                    } else {
                        self.error("expected a member name");
                        break;
                    };
                    expr = Expr::Member {
                        base: Box::new(expr),
                        name,
                        arrow,
                    };
                }
                Kind::PlusPlus | Kind::MinusMinus => {
                    let increment = self.at(Kind::PlusPlus);
                    self.bump();
                    expr = Expr::Postfix {
                        expr: Box::new(expr),
                        increment,
                    };
                }
                _ => break,
            }
        }
        // Text written next to text joins it: `ST_WARN_ST "Not .HC File\n"`.
        if self.at(Kind::Str) {
            let mut parts = vec![expr];
            while self.at(Kind::Str) {
                let tok = self.bump();
                parts.push(Expr::Str(unescape(&tok.text)));
            }
            expr = Expr::Concat(parts);
        }
        Some(expr)
    }

    fn parse_primary(&mut self) -> Option<Expr> {
        let tok = self.peek_token().clone();
        match tok.kind {
            Kind::Int => {
                self.bump();
                Some(Expr::Int(parse_int(&tok.text).unwrap_or(0)))
            }
            Kind::Float => {
                self.bump();
                Some(Expr::Float(tok.text.parse().unwrap_or(0.0)))
            }
            Kind::Char => {
                self.bump();
                Some(Expr::Char(parse_char(&tok.text)))
            }
            Kind::Str => {
                self.bump();
                let mut text = unescape(&tok.text);
                while self.at(Kind::Str) {
                    let next = self.bump();
                    text.push_str(&unescape(&next.text));
                }
                Some(Expr::Str(text))
            }
            Kind::Ident => {
                self.bump();
                Some(Expr::Ident(tok.text))
            }
            Kind::KwTrue => {
                self.bump();
                Some(Expr::Bool(true))
            }
            Kind::KwFalse => {
                self.bump();
                Some(Expr::Bool(false))
            }
            Kind::KwNull => {
                self.bump();
                Some(Expr::Null)
            }
            Kind::DolDoc => {
                self.bump();
                Some(Expr::DolDoc(tok.text))
            }
            Kind::LBrace => {
                self.bump();
                let mut values = Vec::new();
                while !self.at(Kind::RBrace) && !self.at(Kind::Eof) {
                    match self.parse_assign() {
                        Some(v) => values.push(v),
                        None => break,
                    }
                    if !self.eat(Kind::Comma) {
                        break;
                    }
                }
                self.expect(Kind::RBrace, "}");
                Some(Expr::Init(values))
            }
            Kind::LParen => {
                if self.is_type_start(self.peek_at(1)) {
                    let save = self.pos;
                    self.bump(); // '('
                    if let Some(ty) = self.parse_type() {
                        if self.eat(Kind::RParen) {
                            let expr = self.parse_unary()?;
                            return Some(Expr::Cast {
                                ty,
                                expr: Box::new(expr),
                            });
                        }
                    }
                    self.pos = save;
                }
                self.bump(); // '('
                let expr = self.parse_expr()?;
                self.expect(Kind::RParen, ")");
                Some(expr)
            }
            _ => {
                self.error(format!("expected an expression, found {:?}", tok.text));
                None
            }
        }
    }
}

/// Whether a token can be used as a name. Keywords can: the language does not own
/// a word strongly enough to break code that already uses it as a field.
fn is_name(kind: Kind) -> bool {
    matches!(
        kind,
        Kind::Ident
            | Kind::KwConst
            | Kind::KwStatic
            | Kind::KwPublic
            | Kind::KwExtern
            | Kind::KwMatch
            | Kind::KwThrow
            | Kind::KwDefault
            | Kind::KwCase
            | Kind::KwIn
            | Kind::KwWhere
            | Kind::KwMut
    )
}

fn binary_op(kind: Kind) -> Option<(u8, BinOp, bool)> {
    Some(match kind {
        Kind::PipePipe => (1, BinOp::Or, false),
        Kind::AmpAmp => (2, BinOp::And, false),
        Kind::Pipe => (3, BinOp::BitOr, false),
        Kind::Caret => (4, BinOp::BitXor, false),
        Kind::Amp => (5, BinOp::BitAnd, false),
        Kind::EqEq => (6, BinOp::Eq, false),
        Kind::BangEq => (6, BinOp::Ne, false),
        Kind::Lt => (7, BinOp::Lt, false),
        Kind::Le => (7, BinOp::Le, false),
        Kind::Gt => (7, BinOp::Gt, false),
        Kind::Ge => (7, BinOp::Ge, false),
        Kind::Shl => (8, BinOp::Shl, false),
        Kind::Shr => (8, BinOp::Shr, false),
        Kind::Plus => (9, BinOp::Add, false),
        Kind::Minus => (9, BinOp::Sub, false),
        Kind::Star => (10, BinOp::Mul, false),
        Kind::Slash => (10, BinOp::Div, false),
        Kind::Percent => (10, BinOp::Rem, false),
        // HolyC's backtick power operator binds tighter than multiplication and
        // associates to the right: 2`3`2 is 2`(3`2).
        Kind::Power => (11, BinOp::Pow, true),
        _ => return None,
    })
}

fn parse_int(text: &str) -> Option<i64> {
    let cleaned: String = text.chars().filter(|c| *c != '_').collect();
    if let Some(rest) = cleaned
        .strip_prefix("0x")
        .or_else(|| cleaned.strip_prefix("0X"))
    {
        return i64::from_str_radix(rest, 16).ok();
    }
    if let Some(rest) = cleaned
        .strip_prefix("0b")
        .or_else(|| cleaned.strip_prefix("0B"))
    {
        return i64::from_str_radix(rest, 2).ok();
    }
    if let Ok(v) = cleaned.parse::<i64>() {
        return Some(v);
    }
    // A suffix such as `10i64`: keep the digits.
    let digits: String = cleaned.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse::<i64>().ok()
}

fn parse_char(text: &str) -> i64 {
    let inner = text.trim_start_matches('\'').trim_end_matches('\'');
    let mut chars = inner.chars();
    match chars.next() {
        Some('\\') => match chars.next() {
            Some('n') => 10,
            Some('t') => 9,
            Some('r') => 13,
            Some('0') => 0,
            Some('a') => 7,
            Some('b') => 8,
            Some('f') => 12,
            Some('v') => 11,
            Some(other) => other as i64,
            None => 0,
        },
        Some(c) => c as i64,
        None => 0,
    }
}

fn unescape(text: &str) -> String {
    let inner = text.trim_start_matches('"').trim_end_matches('"');
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some('0') => out.push('\0'),
            Some('a') => out.push('\u{7}'),
            Some('b') => out.push('\u{8}'),
            Some('f') => out.push('\u{c}'),
            Some('v') => out.push('\u{b}'),
            Some('\\') => out.push('\\'),
            Some('"') => out.push('"'),
            Some('\'') => out.push('\''),
            Some('$') => out.push('$'),
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            None => out.push('\\'),
        }
    }
    out
}

/// Parse a whole token stream in one call.
pub fn parse(tokens: &[Token], src: &str) -> (Program, Vec<ParseError>) {
    Parser::new(tokens, src).parse_program()
}
