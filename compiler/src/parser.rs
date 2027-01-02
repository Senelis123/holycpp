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
    /// Type names the rest of the tree defines. A file that does not include a
    /// header still sees its classes here, which is what lets the parser tell a
    /// memory attribute from a type in `_extern SYS_CODE_BP CBlkPool *p;`.
    known_types: HashSet<String>,
    errors: Vec<ParseError>,
    /// Extra items produced by one source statement, such as the second and third
    /// declarator of `I64 a, b, c;`. The parser hands them out one at a time.
    pending: Vec<Item>,
    /// The value of every enum constant seen so far, so an array bound can use one:
    /// `I64 a[B*20]` is an array of 820 slots, and reading the bound as a length the
    /// parser could not fold gave it one slot and a silent out-of-bounds write.
    constants: std::collections::HashMap<String, crate::consteval::Value>,
    /// The parameter lists of the function-pointer declarators in this file. They
    /// used to be read and thrown away; see `FnSigs`.
    fn_sigs: FnSigs,
}

impl<'a> Parser<'a> {
    /// Parse with the tree's type names in hand.
    pub fn with_types(mut self, names: &HashSet<String>) -> Self {
        self.known_types = names.clone();
        self
    }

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
            known_types: HashSet::new(),
            errors: Vec::new(),
            pending: Vec::new(),
            constants: std::collections::HashMap::new(),
            fn_sigs: FnSigs::default(),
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
        (
            Program {
                items,
                fn_sigs: self.fn_sigs,
            },
            self.errors,
        )
    }

    // ---- token helpers -------------------------------------------------

    fn peek(&self) -> Kind {
        self.tokens
            .get(self.pos)
            .map(|t| t.kind)
            .unwrap_or(Kind::Eof)
    }

    /// Whether a name is a type this file defines or the tree does.
    fn is_known_type(&self, name: &str) -> bool {
        self.type_names.contains(name) || self.known_types.contains(name)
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
            // A `$...$` line of its own is documentation markup for the editor, not
            // code: `Demo/Games/Stadium.HC` puts `$SP,"<1>",BI=1$` in front of
            // `CDC *background;`. Reading it as an expression made the declaration
            // part of a print statement, so the global disappeared and every
            // `background->flags` was an unknown name.
            Kind::DolDoc => {
                self.bump();
                None
            }
            Kind::Hash => Some(self.parse_directive_item()),
            Kind::KwPublic | Kind::KwExtern | Kind::KwStatic | Kind::KwConst => {
                self.bump();
                self.parse_item()
            }
            // `U16i union U16 { ... }` puts a sub-int qualifier before the union.
            Kind::Ident
                if matches!(
                    self.peek_at(1),
                    Kind::KwClass | Kind::KwUnion | Kind::KwEnum
                ) =>
            {
                self.bump();
                self.parse_item()
            }
            // `public I64 class CDate { ... }` puts a type in front of the class
            // it describes; the class is the item.
            kind if self.is_type_start(kind)
                && matches!(
                    self.peek_at(1),
                    Kind::KwClass | Kind::KwUnion | Kind::KwEnum
                ) =>
            {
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
            kind if self.is_type_start(kind) || self.looks_like_decl(true) => {
                let interrupt_number = self.skip_modifiers();
                let ty = self.parse_type()?;
                let decls = self.parse_declarators(ty, true, interrupt_number)?;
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
        let mut cur_line = span.start.line;
        while !self.at(Kind::Eof) {
            let tok = self.peek_token();
            let same_line = tok.span.start.line == cur_line;
            let continued = self.has_continuation(last_end, tok.span.start.offset);
            if !same_line && !continued {
                break;
            }
            last_end = tok.span.end.offset;
            cur_line = tok.span.start.line;
            tokens.push(self.bump());
        }
        (name, tokens, span)
    }

    fn has_continuation(&self, from: u32, to: u32) -> bool {
        let (from, to) = (from as usize, to as usize);
        if to <= from || to > self.src.len() {
            return false;
        }
        let between = &self.src[from..to];
        // Only a backslash at the very end of a line continues it. Testing for a
        // backslash anywhere in the gap let a comment full of `\n` escapes pull
        // the next declaration into the directive.
        let Some(last_break) = between.rfind('\n') else {
            return false;
        };
        let before = between[..last_break].trim_end_matches('\r');
        before.ends_with('\\')
    }

    fn parse_class_item(&mut self) -> Item {
        let is_union = self.at(Kind::KwUnion);
        let span = self.span();
        self.bump();
        // `class CFoo:CBar` inherits; the base is recorded by name and resolved
        // later, when headers are expanded.
        // `class {...} head, *tail;` defines a type and its variables in one go.
        let anonymous = self.at(Kind::LBrace);
        // `union U16 { ... }` names the union with a type keyword, and HolyC does
        // not mind: a word is a word. Only a brace means "no name".
        let name = if anonymous {
            String::new()
        } else if self.at(Kind::Semicolon) || self.at(Kind::Eof) {
            self.error("expected a name after class or union");
            String::new()
        } else {
            self.bump().text
        };
        if self.at(Kind::Semicolon) {
            // `extern class CDoc;` only says the name is a type; the body comes
            // later, in a header this file may never include. The name still has to
            // travel, because `CDoc *sys_clip_doc;` in a file with no includes has
            // nothing else to go on, and reading the name as a value made the whole
            // declaration a multiplication.
            self.bump();
            self.type_names.insert(name.clone());
            return Item::Class(ClassDef {
                name,
                file: String::new(),
                forward: true,
                parent: None,
                fields: Vec::new(),
                is_union,
                union_groups: Vec::new(),
                span,
            });
        }
        if !self.at(Kind::LBrace) && !self.at(Kind::Colon) {
            // `class Foo *ptr;` - a use of the type, not a definition.
            self.type_names.insert(name.clone());
            let mut ty = Type {
                base: name,
                pointers: 0,
                array: None,
                more: Vec::new(),
                span,
            };
            while self.eat(Kind::Star) {
                ty.pointers += 1;
            }
            if let Some(decls) = self.parse_declarators(ty, true, None) {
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
        let mut parent = None;
        if self.eat(Kind::Colon) {
            if is_name(self.peek()) {
                parent = Some(self.bump().text);
            }
        }
        self.bump(); // '{'
        let mut fields = Vec::new();
        let mut union_groups: Vec<(usize, usize)> = Vec::new();
        while !self.at(Kind::RBrace) && !self.at(Kind::Eof) {
            let before = self.pos;
            if self.eat(Kind::Semicolon) {
                continue;
            }
            if self.at(Kind::KwPublic) || self.at(Kind::KwExtern) {
                self.bump();
                continue;
            }
            // `#define SPHT_ELEM_CODE 1` sits between fields; it is not one.
            if self.at(Kind::Hash) {
                self.parse_directive();
                continue;
            }
            // `$$=-128;` is a DolDoc line inside the class body: documentation.
            if self.at(Kind::DolDoc) {
                let line = self.peek_token().span.start.line;
                while !self.at(Kind::Eof) && self.peek_token().span.start.line == line {
                    self.bump();
                }
                continue;
            }
            // `U16i union U16 { ... }` puts a sub-int qualifier in front of the
            // union it describes. The fields are what the class needs.
            if matches!(self.peek(), Kind::Ident)
                && matches!(
                    self.peek_at(1),
                    Kind::KwClass | Kind::KwUnion | Kind::KwEnum
                )
            {
                self.bump();
                continue;
            }
            // A class may hold an anonymous union: `union { U8 *addr; I64 val; };`
            // Its fields belong to the class, which is the whole point of an
            // anonymous member, so they are merged rather than dropped.
            if self.at(Kind::KwClass) || self.at(Kind::KwUnion) || self.at(Kind::KwEnum) {
                if self.at(Kind::KwEnum) {
                    self.parse_enum_item();
                } else {
                    let named = self.peek_at(1) != Kind::LBrace;
                    let pending_before = self.pending.len();
                    match self.parse_class_item() {
                        Item::Class(mut nested) => {
                            // A declarator after the closing brace is handed back
                            // through `pending`: `union { I64 w; U8 b[8]; } u;` names a
                            // member whose type is an unnamed union. Its fields belong
                            // to that member, not to this class, so the type is
                            // registered under a name of its own and the member points
                            // at it; merging the fields instead left `d.u` with no field
                            // to find.
                            let added: Vec<Item> = self.pending.split_off(pending_before);
                            let mut decls = Vec::new();
                            for item in added {
                                if let Item::Decl(d) = item {
                                    decls.push(d);
                                }
                            }
                            if !named && !decls.is_empty() {
                                let synthetic = format!("{}.{}", name, decls[0].name);
                                nested.name = synthetic.clone();
                                self.type_names.insert(synthetic.clone());
                                self.pending.push(Item::Class(nested));
                                for mut d in decls {
                                    d.ty.base = synthetic.clone();
                                    fields.push(d);
                                }
                            } else {
                                for d in decls {
                                    self.pending.push(Item::Decl(d));
                                }
                                if !named {
                                    // An anonymous union's fields overlap: remember
                                    // which ones, so the layout can put them at one
                                    // offset instead of one after another.
                                    let start = fields.len();
                                    let is_union = nested.is_union;
                                    fields.extend(nested.fields);
                                    if is_union && fields.len() > start {
                                        union_groups.push((start, fields.len()));
                                    }
                                }
                            }
                        }
                        Item::Decl(d) => fields.push(d),
                        _ => {}
                    }
                }
                continue;
            }
            if let Some(ty) = self.parse_type() {
                if let Some(decls) = self.parse_declarators(ty, false, None) {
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
        let class_item = Item::Class(ClassDef {
            name: name.clone(),
            file: String::new(),
            forward: false,
            parent,
            fields,
            is_union,
            union_groups,
            span,
        });
        // `class CGrGlbls { ... } gr;` defines a class and its single instance in
        // one statement. Both have to reach the program: keeping only the variable
        // left every field read through `gr` with no layout to look the field up
        // in, which the backend could only refuse.
        // The name that follows a class body is an instance only when it is the
        // whole declarator: `} gr;`, `} a, b;`, `} *p;`. In `class Foo { union {
        // ... } CHashFun *fun_ptr; }` the next word starts a new field, and
        // reading it as an instance swallowed that field: CMemberLst lost
        // `fun_ptr`, and every `tmpm->fun_ptr` in the compiler was refused.
        let instance_follows = match self.peek() {
            Kind::Star => true,
            Kind::Ident => matches!(
                self.peek_at(1),
                Kind::Semicolon | Kind::Comma | Kind::LBracket | Kind::Assign
            ),
            _ => false,
        };
        if instance_follows {
            let ty = Type {
                base: if name.is_empty() {
                    "class".to_string()
                } else {
                    name
                },
                pointers: 0,
                array: None,
                more: Vec::new(),
                span,
            };
            if let Some(decls) = self.parse_declarators(ty, true, None) {
                self.pending.extend(decls);
            }
            return class_item;
        }
        self.eat(Kind::Semicolon);
        class_item
    }

    /// The length of an array dimension. A literal is itself; anything else is
    /// folded, so `2*3`, `B*20` and `1<<4` are lengths and not "unknown". Zero still
    /// means a length this parser cannot work out, which is what the backend reads
    /// as one element.
    fn array_bound(&mut self) -> usize {
        let Some(expr) = self.parse_assign() else {
            return 0;
        };
        match &expr {
            Expr::Int(n) => *n as usize,
            other => match crate::consteval::eval(other, &self.constants) {
                Some(value) => value.v as usize,
                None => 0,
            },
        }
    }

    /// The value of a variant with no initialiser: one past the variant before it.
    fn next_enum_value(&self, variants: &[crate::ast::EnumVariant]) -> f64 {
        match variants.last() {
            Some(previous) => match self.constants.get(&previous.name) {
                Some(value) => value.v + 1.0,
                None => 0.0,
            },
            None => 0.0,
        }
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
                let name = if let Kind::Ident = self.peek() {
                    self.bump().text
                } else {
                    self.bump();
                    continue;
                };
                // `A = 1` and `A,` and `A`. The value used to be parsed and thrown
                // away, which left `A` as a name the backend had never heard of.
                let value = if self.eat(Kind::Assign) {
                    self.parse_assign()
                } else {
                    None
                };
                let folded = match &value {
                    Some(expr) => crate::consteval::eval(expr, &self.constants),
                    None => Some(crate::consteval::Value {
                        v: self.next_enum_value(&variants),
                        integer: true,
                    }),
                };
                if let Some(folded) = folded {
                    self.constants.insert(name.clone(), folded);
                }
                variants.push(crate::ast::EnumVariant { name, value });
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
        let Some(ty) = self.parse_type() else {
            self.eat(Kind::Semicolon);
            return Item::Directive {
                name: "typedef".to_string(),
                tokens: Vec::new(),
                span,
            };
        };
        if let Kind::Ident = self.peek() {
            let name = self.bump().text;
            self.type_names.insert(name.clone());
            self.eat(Kind::Semicolon);
            return Item::Typedef { name, ty, span };
        }
        // `typedef F64 (*Fp)(F64);` puts the name inside a declarator instead of
        // after the type. Reading only `typedef <type> <name>;` dropped the typedef
        // silently, so every use of `Fp` below it was an unknown name. The shape is
        // the one a declaration already knows how to read, so it is read here too:
        // the pointer type carries the declarator's span, and the signature goes into
        // the program's function-pointer table, which is what a call through a
        // variable of this typedef'd type needs.
        if self.at(Kind::LParen) && self.peek_at(1) == Kind::Star {
            let fp_span = self.span();
            self.bump(); // '('
            let mut fp_ty = ty;
            while self.eat(Kind::Star) {
                fp_ty.pointers += 1;
            }
            let name = if let Kind::Ident = self.peek() {
                self.bump().text
            } else {
                self.error("expected a name in the typedef's declarator");
                String::new()
            };
            while self.eat(Kind::LBracket) {
                let mut n = 0usize;
                if !self.at(Kind::RBracket) {
                    n = self.array_bound();
                }
                self.expect(Kind::RBracket, "]");
                if fp_ty.array.is_some() {
                    fp_ty.more.push(n);
                } else {
                    fp_ty.array = Some(n);
                }
            }
            self.expect(Kind::RParen, ")");
            // `I64 (*Matrix)[4]` is a pointer to a row, not a function pointer: the
            // brackets after the parens belong to the pointee, so there is no
            // signature to record.
            if self.at(Kind::LBracket) && fp_ty.array.is_none() {
                let mut dims: Vec<usize> = Vec::new();
                while self.eat(Kind::LBracket) {
                    let mut n = 0usize;
                    if !self.at(Kind::RBracket) {
                        n = self.array_bound();
                    }
                    self.expect(Kind::RBracket, "]");
                    dims.push(n);
                }
                fp_ty.more = dims;
            }
            if self.at(Kind::LParen) {
                let (params, varargs) = self.parse_params();
                fp_ty.span = fp_span;
                self.fn_sigs.insert(
                    &fp_ty,
                    FnSig {
                        params: params.into_iter().map(|p| p.ty).collect(),
                        varargs,
                    },
                );
            }
            self.eat(Kind::Semicolon);
            if !name.is_empty() {
                self.type_names.insert(name.clone());
            }
            return Item::Typedef { name, ty: fp_ty, span };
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
    fn looks_like_decl(&self, top_level: bool) -> bool {
        // `_extern _D3_DIV CD3 *D3Div(...)`: a run of three names at file scope is
        // tags, then a type, then the declarator. Nothing else starts that way.
        if top_level && self.peek_at(1) == Kind::Ident && self.peek_at(2) == Kind::Ident {
            return true;
        }
        match self.peek() {
            Kind::KwClass | Kind::KwUnion | Kind::KwStatic | Kind::KwConst => true,
            // A name followed by a name is only a declaration if something that
            // belongs to a declarator comes next. Without that check, the bare
            // assembly mnemonics HolyC allows in a body (`PUSHFD` then `CLI`)
            // read as a type and a variable.
            // `interrupt U0 IntMy40()` and `argpop I64 CallStkGrow(...)`: a
            // function flag in front of a type is a declaration, not an
            // expression that happens to start with a name.
            Kind::Ident
                if Self::is_func_flag(self.peek_token().text.as_str())
                    && (matches!(self.peek_at(1), Kind::Ident)
                        || self.is_type_start(self.peek_at(1))
                        || Self::is_modifier(self.peek_at(1))
                        || self.flag_number_then_type()) =>
            {
                true
            }
            // `SYS_CODE_BP U32 x[1];` is an attribute in front of a built-in type:
            // the first name is not a type and the second one is, so the statement
            // is a declaration and not two expressions in a row.
            // An attribute run in front of a type. The run can be one name
            // (`_extern CMP_TEMPLATES U32 x;` has `_extern` skipped already) or two
            // (`A_B B_C U32 x[1];`), and what follows the type can be a name or a
            // star (`SYS_CODE_BP U32 *x;`). Each shape used to fall through to the
            // expression parser and leave a stray statement behind.
            Kind::Ident
                if !self.is_known_type(&self.peek_token().text)
                    && ((self.is_type_start(self.peek_at(1))
                        && matches!(self.peek_at(2), Kind::Ident | Kind::Star))
                        || (matches!(self.peek_at(1), Kind::Ident)
                            && self.is_type_start(self.peek_at(2))
                            && matches!(self.peek_at(3), Kind::Ident | Kind::Star))) =>
            {
                true
            }
            Kind::Ident => match self.peek_at(1) {
                Kind::Ident => {
                    matches!(
                    self.peek_at(2),
                    Kind::Semicolon
                        | Kind::Comma
                        | Kind::Assign
                        | Kind::LBracket
                        | Kind::RBracket
                        | Kind::Star
                )
                // `CDate GetDate(...)` declares a function whose return type this
                // file never declares. That reading is only safe at file scope: in
                // a body, `CLI` followed by `LBts(&x,..)` is a bare asm mnemonic
                // and then a call, which is exactly what the check above rejects.
                || (top_level && self.peek_at(2) == Kind::LParen)
                }
                // `CMemberLst **tmpm1,*tmpm2;` is a declaration: the star run is
                // the pointer depth, and one star or three read the same way. With
                // only one star accepted, `T **p` parsed as multiplication and the
                // name reached the backend unknown.
                Kind::Star => {
                    let mut ahead = 1;
                    while self.peek_at(ahead) == Kind::Star {
                        ahead += 1;
                    }
                    // `CFoo *(*g)(I64 x);` is a function-pointer declarator: after
                    // the star run comes `(`, then the star that belongs to the name.
                    // `a * (b)` is multiplication and has no star inside the parens.
                    (matches!(self.peek_at(ahead), Kind::Ident))
                        || (self.peek_at(ahead) == Kind::LParen
                            && self.peek_at(ahead + 1) == Kind::Star
                            && matches!(self.peek_at(ahead + 2), Kind::Ident))
                }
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

    /// `static`, `const`, `extern` and `public`: modifiers that can sit anywhere
    /// among the attributes in front of a type.
    fn is_modifier(kind: Kind) -> bool {
        matches!(
            kind,
            Kind::KwStatic | Kind::KwConst | Kind::KwExtern | Kind::KwPublic
        )
    }

    /// The words HolyC puts in front of a return type that are not types:
    /// `interrupt U0 IntMy40()`, `argpop I64 CallStkGrow(...)`, `_intern`,
    /// `_RET` and `noreg`.
    fn is_func_flag(word: &str) -> bool {
        matches!(word, "interrupt" | "argpop" | "_intern" | "_RET" | "noreg")
    }

    /// A function flag, the number it carries, and then a type:
    /// `public _intern IC_BSF I64 Bsf(I64 x);`, which reads `_intern 0x7E I64`
    /// once `IC_BSF` has been expanded. The kernel declares every routine the
    /// compiler calls through an interrupt this way, so the number is part of
    /// the declaration and not an expression in front of it.
    fn flag_number_then_type(&self) -> bool {
        matches!(self.peek_at(1), Kind::Int)
            && (matches!(self.peek_at(2), Kind::Ident) || self.is_type_start(self.peek_at(2)))
    }

    /// Names before the type that the compiler has not seen yet: `_extern`,
    /// `_TASK_CONTEXT_RESTORE`. They are attributes, and the giveaway is that a
    /// real type keyword follows them.
    fn skip_modifiers(&mut self) -> Option<i64> {
        let mut interrupt_number = None;
        // Modifiers and function flags interleave. `public argpop extern I64
        // CallStkGrow(...)` in KernelC.HH puts the flag between two keyword
        // modifiers, so one loop consumes both classes: two passes, one for the
        // keywords and then one for the flags, left `argpop` to be read as the
        // return type and it reached the backend as a name.
        loop {
            if Self::is_modifier(self.peek()) {
                self.bump();
                continue;
            }
            if !matches!(self.peek(), Kind::Ident) {
                break;
            }
            // HolyC's function flags sit in front of the return type and are not
            // types themselves: `interrupt U0 IntMy40()` is an interrupt handler,
            // `argpop I64 CallStkGrow(...)` pops its arguments, and `_intern` and
            // `_RET` mark a routine the compiler calls. Reading `interrupt` as the
            // return type left the whole declaration unparsed.
            let word = self.peek_token().text.clone();
            if Self::is_func_flag(word.as_str()) {
                if matches!(self.peek_at(1), Kind::Ident)
                    || self.is_type_start(self.peek_at(1))
                    || Self::is_modifier(self.peek_at(1))
                {
                    self.bump();
                    continue;
                }
                // `public _intern IC_BSF I64 Bsf(I64 x);` carries the interrupt
                // number the routine answers to as an attribute, and by the time
                // the parser sees the declaration the preprocessor has turned
                // `IC_BSF` into `0x7E`. A flag word, a number and then a type is
                // that shape; reading the number as an expression left the whole
                // declaration unparsed and `_intern` reached the backend as a name.
                if self.flag_number_then_type() {
                    self.bump();
                    // The number itself, so a call to this routine can be the
                    // interrupt it answers to instead of a call by name.
                    interrupt_number = parse_int(&self.peek_token().text);
                    self.bump();
                    continue;
                }
            }
            let mut j = 1;
            while matches!(self.peek_at(j), Kind::Ident) {
                j += 1;
            }
            // `_extern _HASH_FIND CHash *HashFind(...)`: the type is a name too, so
            // the giveaway is a run of three or more names. Two names are a type
            // and a declarator (`CColor x;`), and skipping there loses the type.
            let mut stars = 2usize;
            while self.peek_at(stars) == Kind::Star {
                stars += 1;
            }
            let starred_function = j == 2
                && stars > 2
                && self.peek_at(stars) == Kind::Ident
                && self.peek_at(stars + 1) == Kind::LParen;
            if j >= 3 || starred_function {
                self.bump();
                continue;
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
        interrupt_number
    }

    fn parse_type(&mut self) -> Option<Type> {
        let span = self.span();
        let base = match self.peek() {
            // A name in type position is not a definition. It used to be recorded
            // here, and one mis-parse then made that name a "type" for the rest of
            // the file, so a later `i=0;` read as a declaration. Only typedef, class
            // and enum definitions register a name now.
            // `public _extern SYS_CODE_BP CBlkPool *sys_code_bp;` puts a memory
            // attribute in front of the type. When the first name is not a type this
            // file knows and the next one is, the first is the attribute.
            Kind::Ident
                if !self.is_known_type(&self.peek_token().text)
                    && self
                        .tokens
                        .get(self.pos + 1)
                        .map(|t| {
                            // A built-in type keyword is a type this file knows
                            // without anyone declaring it: `_extern U32 x[1];` puts
                            // the attribute in front of `U32`, not in front of a name.
                            self.is_type_start(t.kind)
                                || (t.kind == Kind::Ident && self.is_known_type(&t.text))
                        })
                        .unwrap_or(false) =>
            {
                self.bump();
                self.bump().text
            }
            // The same shape, but the type is defined in another file of the tree:
            // `public _extern SYS_CODE_BP CBlkPool *sys_code_bp;` in KernelB.HH
            // names a class from KernelA.HH, so this file does not know it yet.
            // An all-caps first name in front of a CamelCase second one is a
            // memory attribute, not a type: HolyC's types are CamelCase or all
            // caps, and a declaration whose type is a single CamelCase name keeps
            // working because that branch above is tried first.
            Kind::Ident
                if !self.is_known_type(&self.peek_token().text)
                    && is_shouty(&self.peek_token().text)
                    && self
                        .tokens
                        .get(self.pos + 1)
                        .map(|t| {
                            (t.kind == Kind::Ident || self.is_type_start(t.kind))
                                && (is_camel(&t.text)
                                    // `SYS_CPU_STRUCTS CCPU *cpu_structs;`: the
                                    // second name is a type whose letters are all
                                    // caps, so the star after it is what tells the
                                    // attribute from the type.
                                    || (t.text.chars().next().map(|c| c.is_ascii_uppercase())
                                        == Some(true)
                                        && self
                                            .tokens
                                            .get(self.pos + 2)
                                            .map(|n| n.kind == Kind::Star)
                                            .unwrap_or(false)))
                        })
                        .unwrap_or(false) =>
            {
                self.bump();
                self.bump().text
            }
            Kind::Ident => self.bump().text,
            kind if self.is_type_start(kind) => self.bump().text,
            Kind::KwClass | Kind::KwUnion => {
                self.bump();
                match self.peek() {
                    Kind::Ident => self.bump().text,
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
        let mut more: Vec<usize> = Vec::new();
        if self.eat(Kind::LBracket) {
            if !self.at(Kind::RBracket) {
                // A dimension this pass cannot fold is still a dimension:
                // `CMemUnused *heap_hash[MEM_HEAP_HASH_SIZE/sizeof(U8 *)]` is an
                // array of pointers, and dropping the brackets made `heap_hash[i]`
                // read as the class the pointers point at. Zero means "an array of
                // a length the parser cannot fold yet", and the size of one element
                // is all this backend needs.
                array = Some(self.array_bound());
            }
            self.expect(Kind::RBracket, "]");
            while self.eat(Kind::LBracket) {
                let mut n = 0usize;
                if !self.at(Kind::RBracket) {
                    n = self.array_bound();
                }
                more.push(n);
                self.expect(Kind::RBracket, "]");
            }
        }
        Some(Type {
            base,
            pointers,
            array,
            more,
            span,
        })
    }

    /// One or more declarators sharing a type: `I64 a, b=2, *c;`. A `(` after the
    /// name makes it a function instead, which is the only place HolyC and C
    /// disagree about what the parentheses mean.
    fn parse_declarators(
        &mut self,
        ty: Type,
        top_level: bool,
        interrupt_number: Option<i64>,
    ) -> Option<Vec<Item>> {
        let mut items = Vec::new();
        // In `U8 *a, b;` the star belongs to the first declarator only, so the
        // type-level pointers are used once and the rest start from the base.
        let mut first_declarator = true;
        loop {
            let span = self.span();
            // `U0 (*fp_old_scrn_update)(CDC *dc);` declares a function pointer:
            // the name sits inside the parens and the signature follows them.
            if self.at(Kind::LParen) && self.peek_at(1) == Kind::Star {
                // Where the declarator starts. The pointer type carries it, so a
                // call through the pointer can find its signature again, and two
                // pointers declared in one statement stay apart.
                let fp_span = self.span();
                self.bump(); // '('
                let mut fp_ty = ty.clone();
                while self.eat(Kind::Star) {
                    fp_ty.pointers += 1;
                }
                let fp_name = if let Kind::Ident = self.peek() {
                    self.bump().text
                } else {
                    String::new()
                };
                // `I64 (*t[2])(I64,I64)` is an array of function pointers: the
                // brackets after the name are dimensions of the pointer itself.
                while self.eat(Kind::LBracket) {
                    let mut n = 0usize;
                    if !self.at(Kind::RBracket) {
                        if let Some(Expr::Int(v)) = self.parse_assign() {
                            n = v as usize;
                        }
                    }
                    if fp_ty.array.is_some() {
                        fp_ty.more.push(n);
                    } else {
                        fp_ty.array = Some(n);
                    }
                    self.expect(Kind::RBracket, "]");
                }
                // `I64 (*Pick())(I64)` is a function that returns a function pointer:
                // the name carries its own parameter list, then the paren that closes
                // the declarator, then the signature of what it returns. That trailing
                // signature is the return type's, so a call through `Pick()` converts
                // its argument the way a call through a declared pointer does; it used
                // to be skipped by counting parentheses, which left the returned
                // pointer with no parameter types at all.
                if !fp_name.is_empty() && self.at(Kind::LParen) {
                    let (params, varargs) = self.parse_params();
                    self.expect(Kind::RParen, ")");
                    if self.at(Kind::LParen) {
                        let sig_span = self.span();
                        let (sig_params, sig_varargs) = self.parse_params();
                        fp_ty.span = sig_span;
                        self.fn_sigs.insert(
                            &fp_ty,
                            FnSig {
                                params: sig_params.into_iter().map(|p| p.ty).collect(),
                                varargs: sig_varargs,
                            },
                        );
                    }
                    let body = if self.at(Kind::LBrace) {
                        self.parse_block()
                    } else {
                        self.eat(Kind::Semicolon);
                        None
                    };
                    items.push(Item::Function(Function {
                        name: fp_name,
                        file: String::new(),
                        ret: fp_ty,
                        params,
                        varargs,
                        implicit_params: Parser::vararg_bindings(varargs, span),
                        interrupt_number,
                        body,
                        span,
                    }));
                    return Some(items);
                }
                self.expect(Kind::RParen, ")");
                // `I64 (*p)[2]` is not a function pointer: the brackets after the
                // parens belong to what `p` points at, so `p` is a pointer whose
                // pointee is a row of two. Leaving them unconsumed made the file stop
                // at the `[`, and guessing a plain `I64 *` there would index with the
                // wrong stride.
                if self.at(Kind::LBracket) && fp_ty.array.is_none() {
                    let mut dims: Vec<usize> = Vec::new();
                    while self.eat(Kind::LBracket) {
                        let mut n = 0usize;
                        if !self.at(Kind::RBracket) {
                            n = self.array_bound();
                        }
                        self.expect(Kind::RBracket, "]");
                        dims.push(n);
                    }
                    fp_ty.more = dims;
                }
                // The signature of the pointer. Counting parentheses was enough to
                // find the end of it and threw away the only thing a call through
                // the pointer needs: the parameter types. `dp(7,1.25)` passed an I64
                // where an F64 was wanted, and answered 1.25 where C answers 8.25.
                let mut fn_sig = None;
                if self.at(Kind::LParen) {
                    let (params, varargs) = self.parse_params();
                    fn_sig = Some(FnSig {
                        params: params.into_iter().map(|p| p.ty).collect(),
                        varargs,
                    });
                }
                if let Some(sig) = fn_sig {
                    fp_ty.span = fp_span;
                    self.fn_sigs.insert(&fp_ty, sig);
                }
                let init = if self.eat(Kind::Assign) {
                    self.parse_assign()
                } else {
                    None
                };
                items.push(Item::Decl(VarDecl {
                file: String::new(),
                    name: fp_name,
                    ty: fp_ty,
                    init,
                    span,
                }));
                if self.eat(Kind::Comma) {
                    continue;
                }
                self.expect(Kind::Semicolon, ";");
                return Some(items);
            }
            // `U8 *a, *b;`: the star belongs to the declarator, not the type.
            let mut leading_stars = 0u32;
            while self.eat(Kind::Star) {
                leading_stars += 1;
            }
            // `Θ$SY,3$n$SY,0$` writes a subscript inside the name.
            while self.at(Kind::DolDoc) && self.peek_at(1) == Kind::Ident {
                self.bump();
            }
            let mut name = match self.peek() {
                Kind::Ident => {
                    // `Θ$SY,3$n$SY,0$` writes a subscript inside the name, so the
                    // pieces either side of the markup are one name.
                    let mut text = self.bump().text;
                    while self.at(Kind::DolDoc) {
                        self.bump();
                        if matches!(self.peek(), Kind::Ident) {
                            text.push_str(&self.bump().text);
                        }
                    }
                    text
                }
                // `CGDTEntry null;` names a field with a keyword, and HolyC allows
                // it: a word is a word.
                kind if is_name(kind) => self.bump().text,
                _ => {
                    if top_level {
                        self.error("expected a declarator name");
                    }
                    return if items.is_empty() { None } else { Some(items) };
                }
            };
            // `I64 noreg i;`, `U8 reg *dst;` and `I64 reg RSI *p;` put storage
            // attributes where the name would be. When another name follows the
            // candidate, the candidate was an attribute: its stars belong to the
            // declarator and the next name is the real one.
            loop {
                // Look at the run of names and stars that follows the candidate.
                let mut ahead = 0usize;
                let mut names = 0usize;
                loop {
                    match self.peek_at(ahead) {
                        Kind::Star => ahead += 1,
                        Kind::Ident => {
                            names += 1;
                            ahead += 1;
                        }
                        _ => break,
                    }
                }
                if names == 0
                    || !matches!(
                        self.peek_at(ahead),
                        Kind::LBracket | Kind::Assign | Kind::Comma | Kind::Semicolon
                    )
                {
                    break;
                }
                // The candidate was an attribute; the last name in the run is the
                // declarator and the stars along the way belong to it.
                while names > 1 || self.peek_at(0) == Kind::Star {
                    if self.peek() == Kind::Star {
                        self.bump();
                        leading_stars += 1;
                    } else {
                        self.bump();
                        names -= 1;
                    }
                }
                name = self.bump().text;
            }
            if self.at(Kind::LParen) {
                let (params, varargs) = self.parse_params();
                let body = if self.at(Kind::LBrace) {
                    self.parse_block()
                } else {
                    self.eat(Kind::Semicolon);
                    None
                };
                items.push(Item::Function(Function {
                    name,
                    file: String::new(),
                    ret: ty.clone(),
                    params,
                    varargs,
                    implicit_params: Parser::vararg_bindings(varargs, span),
                    interrupt_number,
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
            let mut had_brackets = false;
            while self.eat(Kind::LBracket) {
                had_brackets = true;
                // The size is an expression: `I32 bugs_x[BUGS_NUM]`. A constant
                // the parser cannot fold yet is not an error, it is a later pass.
                let mut n = 0usize;
                if !self.at(Kind::RBracket) {
                    // Zero marks an array whose length the parser cannot fold; see
                    // `type_after_pointer` above.
                    n = self.array_bound();
                }
                if had_brackets && decl_ty.array.is_some() {
                    // A second pair of brackets is a second dimension.
                    decl_ty.more.push(n);
                } else {
                    decl_ty.array = Some(n);
                }
                self.expect(Kind::RBracket, "]");
            }
            // `U8 date[512] format "%s";` is HolyC's formatted initializer: the
            // value follows the word `format` with no `=` in between.
            // `U8 date[512] format "%s";` and `I64 age print_str "%2d" dft_val 38;`
            // both put the initializer after a word instead of an `=`.
            let formatted = matches!(self.peek(), Kind::Ident)
                && matches!(
                    self.peek_token().text.as_str(),
                    "format" | "print_str" | "dft_val"
                );
            let mut init = None;
            if formatted {
                let word = self.bump().text;
                // The format string belongs to the word, not to the value.
                if self.at(Kind::Str) {
                    self.bump();
                }
                if word != "dft_val"
                    && matches!(self.peek(), Kind::Ident)
                    && self.peek_token().text == "dft_val"
                {
                    self.bump();
                }
                // `Bool pop_up format "..."` carries no default value at all.
                if !self.at(Kind::Semicolon) && !self.at(Kind::Comma) {
                    init = self.parse_assign();
                }
                // `dft_val 6/2 output_fun &RankOut` and `dft_val 38 percentile 54.2`
                // name a display function and a percentile after the value.
                while matches!(self.peek(), Kind::Ident)
                    && matches!(self.peek_token().text.as_str(), "output_fun" | "percentile")
                {
                    self.bump();
                    let _ = self.parse_assign();
                }
            } else if self.eat(Kind::Assign) {
                init = self.parse_assign();
            }
            // `CColor t[N]=A,B,C;` is one initializer, not three declarators. A comma
            // continues the initializer unless what follows can start a declarator.
            while init.is_some()
                && self.at(Kind::Comma)
                && !self.comma_starts_declarator(had_brackets)
            {
                self.bump();
                if let Some(more) = self.parse_assign() {
                    let first = init.take().unwrap();
                    let mut parts = match first {
                        Expr::Comma(list) => list,
                        other => vec![other],
                    };
                    parts.push(more);
                    init = Some(Expr::Comma(parts));
                }
            }
            // HolyC closes a brace-less initializer list with `};`, so a closing
            // brace has to be accepted where a semicolon is expected.
            if self.at(Kind::RBrace) && init.is_some() {
                self.bump();
            }
            items.push(Item::Decl(VarDecl {
                file: String::new(),
                name,
                ty: decl_ty,
                init,
                span,
            }));
            if self.eat(Kind::Comma) {
                // `I64 cur_dc,;` leaves a hole where a declarator would go.
                if self.at(Kind::Semicolon) {
                    self.bump();
                    return Some(items);
                }
                continue;
            }
            self.expect(Kind::Semicolon, ";");
            return Some(items);
        }
    }

    /// Whether the token after the comma starts a new declarator rather than
    /// continuing an initializer.
    ///
    /// The hard case is a bracketed declarator, because HolyC writes both
    /// `U8 tag[512] format "..", file[512] format "..";` (two declarators) and
    /// `CColor t[N]=A,B,C;` (one initializer list). A name followed by `[` is a
    /// declarator; a name followed by a comma, in a bracketed declaration, is the
    /// next value of the list.
    fn comma_starts_declarator(&self, had_brackets: bool) -> bool {
        // `reg R13 c` puts a register hint where the declarator name goes.
        if let Some(tok) = self.tokens.get(self.pos + 1) {
            if matches!(tok.text.as_str(), "reg" | "noreg") {
                return true;
            }
        }
        match (self.peek_at(1), self.peek_at(2)) {
            // `,Θ$SY,3$n$SY,0$` is the next declarator with markup in its name.
            (Kind::Ident, Kind::DolDoc) => true,
            (Kind::Ident, Kind::LBracket) => true,
            (Kind::Ident, Kind::Assign) => true,
            (Kind::Ident, Kind::Comma) | (Kind::Ident, Kind::Semicolon) => !had_brackets,
            (Kind::Ident, Kind::Ident) => {
                let mut i = 2;
                let mut found = false;
                while matches!(self.peek_at(i), Kind::Ident) {
                    if self.tokens[self.pos + i].text == "format" {
                        found = true;
                        break;
                    }
                    i += 1;
                }
                found
            }
            (Kind::Star, _) => true,
            _ => false,
        }
    }

    /// The two names a `...` function has in its body: the count of the extra
    /// arguments and the array of them. HolyC does not make the source write them.
    fn vararg_bindings(varargs: bool, span: Span) -> Vec<Param> {
        if !varargs {
            return Vec::new();
        }
        let ty = |base: &str, pointers: u32| Type {
            base: base.to_string(),
            pointers,
            array: None,
            more: Vec::new(),
            span,
        };
        vec![
            Param {
                name: "argc".to_string(),
                ty: ty("I64", 0),
                default: None,
            },
            // `I64 *argv`, which is how the corpus itself writes the pair:
            // `I64 LastFun(I64 argc,I64 *argv)`. One machine word per argument; the
            // body decides whether a word is a number or an address.
            Param {
                name: "argv".to_string(),
                ty: ty("I64", 1),
                default: None,
            },
        ]
    }

    fn parse_params(&mut self) -> (Vec<Param>, bool) {
        let mut params = Vec::new();
        let mut varargs = false;
        if !self.eat(Kind::LParen) {
            return (params, varargs);
        }
        if self.eat(Kind::RParen) {
            return (params, varargs);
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
                varargs = true;
                break;
            }
            match self.parse_type() {
                Some(ty) => {
                    // A function pointer parameter: `U8 (*link_cvt)(U8 *link_st)`.
                    let mut ty = ty;
                    if self.at(Kind::LParen) && self.peek_at(1) == Kind::Star {
                        let fp_span = self.span();
                        self.bump(); // '('
                        self.bump(); // '*'
                        ty.pointers += 1;
                        // The name inside the parens is the parameter's name, and
                        // dropping it left every call through `fp_plot` an unknown
                        // name in the backend.
                        let fp_name = if let Kind::Ident = self.peek() {
                            self.bump().text
                        } else {
                            String::new()
                        };
                        self.expect(Kind::RParen, ")");
                        // `I64 F(I64 (*m)[3])` is a parameter that is a pointer to a
                        // row, not a function pointer: the brackets after the parens
                        // say what it points at, and stopping at the `[` refused a
                        // C-style prototype for a two-dimensional array.
                        if self.at(Kind::LBracket) {
                            let mut dims: Vec<usize> = Vec::new();
                            while self.eat(Kind::LBracket) {
                                let mut n = 0usize;
                                if !self.at(Kind::RBracket) {
                                    n = self.array_bound();
                                }
                                self.expect(Kind::RBracket, "]");
                                dims.push(n);
                            }
                            ty.more = dims;
                        }
                        // The signature of the parameter's pointer, kept for the
                        // same reason a declared one is.
                        let mut fn_sig = None;
                        if self.at(Kind::LParen) {
                            let (params, varargs) = self.parse_params();
                            fn_sig = Some(FnSig {
                                params: params.into_iter().map(|p| p.ty).collect(),
                                varargs,
                            });
                        }
                        if let Some(sig) = fn_sig {
                            ty.span = fp_span;
                            self.fn_sigs.insert(&ty, sig);
                        }
                        let default = if self.eat(Kind::Assign) {
                            self.parse_assign()
                        } else {
                            None
                        };
                        params.push(Param {
                            name: fp_name,
                            ty,
                            default,
                        });
                        if !self.eat(Kind::Comma) {
                            break;
                        }
                        continue;
                    }
                    let name = if let Kind::Ident = self.peek() {
                        self.bump().text
                    } else {
                        String::new()
                    };
                    // `I64 Sum(I64 a[3])` and `U8 Fill(U8 s[])`: an array parameter is
                    // a pointer, and the parser stopped at the bracket, so a C-style
                    // prototype could not be written at all. The dimensions are read
                    // and dropped; the parameter is a pointer to the element.
                    let mut ty = ty;
                    // Every dimension is read, and only the first one decays: the
                    // parameter of `I64 sum(I64 m[2][3])` is a pointer whose pointee is
                    // a row of three, so `m[i][j]` steps twenty-four bytes for `i` and
                    // eight for `j`. Dropping the later dimensions made the second
                    // index step a whole row instead of an element.
                    let mut dims: Vec<usize> = Vec::new();
                    while self.at(Kind::LBracket) {
                        self.bump();
                        let mut n = 0usize;
                        if !self.at(Kind::RBracket) {
                            n = self.array_bound();
                        }
                        self.expect(Kind::RBracket, "]");
                        dims.push(n);
                    }
                    // A parameter with no brackets keeps the type it was written
                    // with; only a bracketed one decays to a pointer.
                    if !dims.is_empty() {
                        ty.pointers = ty.pointers.max(1);
                        ty.array = None;
                        ty.more = dims.into_iter().skip(1).collect();
                    }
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
        (params, varargs)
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
            // A `$...$` line of its own is markup inside a body too. The corpus has
            // none today, but the shape fails the same way it did at file scope: a
            // command followed by `CDC *p;` read as one print statement with a
            // concatenated text, and `p` was an unknown name below it. A keyword type
            // (`I64 x;`) stops the expression parser on its own, a class name does not.
            Kind::DolDoc => {
                self.bump();
                Some(Stmt::Empty)
            }
            // HolyC lets an assembly instruction stand alone as a statement, usually
            // with no semicolon: `PUSHFD` / `CLI` around a critical section. Without
            // this the name is read as a type and the statement after it disappears.
            Kind::Ident if crate::token::bare_instruction(&self.peek_token().text).is_some() => {
                let token = self.bump();
                self.eat(Kind::Semicolon);
                Some(Stmt::Expr(Expr::Ident(token.text)))
            }
            // `lock { ... }` runs a block with interrupts off. It is a statement
            // modifier, so it can be the body of an `if`: `if (inhibit) lock {...}
            // else ...`. Reading `lock` as an expression left the block and the
            // `else` behind, and that is the last file in the corpus that did not
            // parse.
            Kind::Ident if self.peek_token().text == "lock" => {
                self.bump();
                if self.peek() == Kind::LBrace {
                    self.parse_block()
                } else {
                    // `lock cnts.jiffies++;` - the modifier can stand in front of one
                    // statement with no braces, which `Demo/MultiCore/Lock.HC` says
                    // out loud in a comment. Reading it as a name left `lock` in the
                    // code as an unknown identifier.
                    self.parse_stmt()
                }
            }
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
                    self.parse_declarators(ty, false, None)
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
            // `MOV U64 [RSI],R13` is an assembly operand line: a mnemonic, then a
            // size word. It is not an expression, so the rest of the line is one
            // statement the backend will not translate yet.
            // `MOV U64 [RSI],R13` and `ADD RCX,R12` are assembly operand lines: a
            // mnemonic, then a size word, a bracket or a register. A declaration
            // cannot look like that, because a register name is never a declarator.
            // A name the compiler already knows as a type is a declaration, not a
            // mnemonic: `UU u;` is a variable of class UU.
            _ if matches!(self.peek(), Kind::Ident)
                && !self.is_type_start(self.peek())
                && looks_like_macro(&self.peek_token().text)
                && (self.is_type_start(self.peek_at(1))
                    || self.peek_at(1) == Kind::LBracket
                    || (self.peek_at(1) == Kind::Ident
                        && self
                            .tokens
                            .get(self.pos + 1)
                            .map(|t| is_register(&t.text))
                            .unwrap_or(false))) =>
            {
                let line = self.peek_token().span.start.line;
                while !self.at(Kind::Eof) && self.peek_token().span.start.line == line {
                    self.bump();
                }
                Some(Stmt::Empty)
            }
            Kind::At => {
                // `@@1:` is an assembly label.
                self.bump();
                while self.at(Kind::At) {
                    self.bump();
                }
                let name = if matches!(self.peek(), Kind::Ident | Kind::Int) {
                    self.bump().text
                } else {
                    String::new()
                };
                // `LOOP @@1` names the label as an operand; only `@@1:` declares it.
                if !self.at(Kind::Colon) {
                    return Some(Stmt::Empty);
                }
                self.bump();
                Some(Stmt::Label(name, Box::new(Stmt::Empty)))
            }
            Kind::KwCase => {
                self.bump();
                // `case:` with nothing before the colon takes one more than the case
                // before it; it is not the default arm.
                if self.at(Kind::Colon) {
                    self.bump();
                    return Some(Stmt::CaseAuto);
                }
                let value = self.parse_assign()?;
                // `case 1..5:` is a range, and it is one case label, not two.
                // `case 3...7:` and `case 1..5:` are both ranges; the lexer gives
                // DotDot then Dot for three dots.
                if self.at(Kind::DotDot) || self.at(Kind::Dot) || self.at(Kind::DotDotEq) {
                    while self.at(Kind::DotDot) || self.at(Kind::Dot) || self.at(Kind::DotDotEq) {
                        self.bump();
                    }
                    let end = self.parse_assign();
                    self.expect(Kind::Colon, ":");
                    return match end {
                        Some(end) => Some(Stmt::CaseRange(value, end)),
                        None => Some(Stmt::Case(value)),
                    };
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
            kind if self.is_decl_start(kind) || self.looks_like_decl(false) => {
                let interrupt_number = self.skip_modifiers();
                let ty = self.parse_type()?;
                let mut decls = self.parse_declarators(ty, false, interrupt_number)?;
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
                // `"text\n";` on its own is HolyC's print statement with nothing
                // after the text, and a print is a comma expression that starts with
                // a string. A bare string was a value nobody used, so the statement
                // printed nothing at all.
                let expr = match expr {
                    Expr::Str(text) => Expr::Comma(vec![Expr::Str(text)]),
                    other => other,
                };
                Some(Stmt::Expr(expr))
            }
        }
    }

    fn is_decl_start(&self, kind: Kind) -> bool {
        // A name that is a type is a declaration only when a declarator can follow:
        // `C x;`, `C *p;`. `C=2;` is an assignment to a variable that happens to
        // share the class's name, and reading it as a declaration refused a valid
        // statement.
        if kind == Kind::Ident {
            return self.is_type_start(kind)
                && matches!(
                    self.peek_at(1),
                    Kind::Ident | Kind::Star | Kind::LParen | Kind::KwClass | Kind::KwUnion
                );
        }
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
        // `'' expr` evaluates and discards. The parser keeps the operand so the
        // expression is still checked; the meaning belongs to the backend.
        if self.at(Kind::Char) && self.peek_token().text == "''" {
            self.bump();
            return self.parse_unary();
        }
        if self.at(Kind::KwSizeof) {
            self.bump();
            // `sizeof(CTask *)` names a type this file may never declare, so a
            // name followed by a star or by another name is read as a type.
            let type_argument = self.at(Kind::LParen)
                && (self.is_type_start(self.peek_at(1))
                    // `sizeof(union V)`: the declaration keyword is part of the
                    // type, and reading the paren as an expression failed on the
                    // keyword. `sizeof(V)` worked, which is how the gap stayed.
                    || (matches!(
                        self.peek_at(1),
                        Kind::KwClass | Kind::KwUnion | Kind::KwEnum
                    ) && self.peek_at(2) == Kind::Ident)
                    || (self.peek_at(1) == Kind::Ident
                        && matches!(self.peek_at(2), Kind::Star | Kind::Ident)));
            if type_argument {
                self.bump();
                if matches!(
                    self.peek(),
                    Kind::KwClass | Kind::KwUnion | Kind::KwEnum
                ) {
                    self.bump();
                }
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
        // Text written next to text joins it: `ST_WARN_ST "Not .HC File\n"`, and
        // `DIR "/" FILE` where the middle is a literal. Names take part because a
        // macro that expands to a string is a name to this parser.
        // HolyC joins a value to a string by juxtaposition: `"x=" x`. A bare name
        // may start one only when the run of names after it ends in a string
        // (`Del(TOS_DIR BOOT_DIR "/OldMBR.BIN.C")`). Without that, a name followed
        // by a name is two statements (`PAUSE` then `task->x--`), not a print.
        // `TOS_DISTRO_DIR BOOT_DIR_KERNEL_BIN_C` is two macros that expand to
        // strings, so a run of macro-shaped names also starts a join.
        let mut ahead = 0usize;
        let mut run_ends_in_string = false;
        let mut macro_run = false;
        loop {
            match self.peek_at(ahead) {
                Kind::Ident => {
                    let text = self
                        .tokens
                        .get(self.pos + ahead)
                        .map(|t| t.text.as_str())
                        .unwrap_or("");
                    if !looks_like_macro(text) {
                        break;
                    }
                    macro_run = true;
                    ahead += 1;
                }
                Kind::Str => {
                    run_ends_in_string = true;
                    break;
                }
                _ => break,
            }
        }
        let has_string = matches!(expr, Expr::Str(_) | Expr::DolDoc(_) | Expr::Concat(_));
        if self.at(Kind::Str)
            || (self.at(Kind::DolDoc) && has_string)
            || (self.at(Kind::Ident) && (has_string || run_ends_in_string || macro_run))
        {
            let mut parts = vec![expr];
            // Only a real string lets a name join; `$ID,2$sys_msg_flags[0]=0;` is
            // markup followed by a statement, not a print.
            let mut seen_string = matches!(parts[0], Expr::Str(_));
            let mut seen_markup = matches!(parts[0], Expr::DolDoc(_));
            loop {
                if self.at(Kind::Str) {
                    let tok = self.bump();
                    parts.push(Expr::Str(unescape(&tok.text)));
                    seen_string = true;
                } else if self.at(Kind::DolDoc) && (seen_string || seen_markup) {
                    // `$HL,0$$FG,6$` is two markup pieces in a row.
                    let tok = self.bump();
                    parts.push(Expr::DolDoc(tok.text));
                    seen_markup = true;
                } else if self.at(Kind::Ident) {
                    // `PUSHFD` then `CLI` are two asm lines, not one print: once a
                    // join starts from macros, only more macros extend it until a
                    // string turns up.
                    let text = self.peek_token().text.clone();
                    if !seen_string && !looks_like_macro(&text) {
                        break;
                    }
                    self.bump();
                    parts.push(Expr::Ident(text));
                } else {
                    break;
                }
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
                // A macro that expands to a string can sit next to a literal:
                // `FileWrite("C:" CFG_DBG_DISTRO_FILE, ...)`. The parser keeps both
                // parts and leaves the join to macro expansion.
                if matches!(self.peek(), Kind::Ident) {
                    let mut parts = vec![Expr::Str(text)];
                    while matches!(self.peek(), Kind::Ident) {
                        let name = self.bump().text;
                        parts.push(Expr::Ident(name));
                        while self.at(Kind::Str) {
                            let next = self.bump();
                            parts.push(Expr::Str(unescape(&next.text)));
                        }
                    }
                    return Some(Expr::Concat(parts));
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
                // `(A *)&b` is a cast to a pointer of a class this file or the tree
                // defines. Only a known type name counts here: treating any name
                // followed by a star as a type would read `(i)*2` as a cast.
                let pointer_cast = matches!(self.peek_at(1), Kind::Ident)
                    && matches!(self.peek_at(2), Kind::Star)
                    && self
                        .tokens
                        .get(self.pos + 1)
                        .map(|t| {
                            self.type_names.contains(&t.text) || self.known_types.contains(&t.text)
                        })
                        .unwrap_or(false);
                if self.is_type_start(self.peek_at(1)) || pointer_cast {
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
            | Kind::KwNull
            | Kind::KwTrue
            | Kind::KwFalse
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

/// Whether an expression is text that a following name or literal can join.
/// The x86-64 registers TempleOS writes in inline assembly.
fn is_register(text: &str) -> bool {
    matches!(
        text,
        "RAX"
            | "RBX"
            | "RCX"
            | "RDX"
            | "RSI"
            | "RDI"
            | "RBP"
            | "RSP"
            | "RIP"
            | "R8"
            | "R9"
            | "R10"
            | "R11"
            | "R12"
            | "R13"
            | "R14"
            | "R15"
            | "EAX"
            | "EBX"
            | "ECX"
            | "EDX"
            | "ESI"
            | "EDI"
            | "EBP"
            | "ESP"
            | "AX"
            | "BX"
            | "CX"
            | "DX"
            | "AL"
            | "AH"
            | "BL"
            | "BH"
            | "CL"
            | "CH"
            | "DL"
            | "DH"
    )
}

/// Whether a name looks like a preprocessor macro: upper case letters and digits,
/// no lower case. TempleOS leans on this shape, and the parser has no macro table
/// to ask, so the shape is the signal.
fn looks_like_macro(text: &str) -> bool {
    !text.is_empty()
        && text.chars().any(|c| c.is_ascii_uppercase())
        && !text.chars().any(|c| c.is_ascii_lowercase())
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
    // A literal that does not fit the signed range is still a number: C reads
    // `0xFFFFFFFFFFFFFFFF` as the unsigned value, and wrapping it to -1 keeps every
    // store and every comparison right. Returning zero for it was neither honest
    // nor right - `U64 v=0xFFFFFFFFFFFFFFFF; v=v+2;` answered 2 instead of 1.
    if let Some(rest) = cleaned
        .strip_prefix("0x")
        .or_else(|| cleaned.strip_prefix("0X"))
    {
        return u64::from_str_radix(rest, 16).ok().map(|v| v as i64);
    }
    if let Some(rest) = cleaned
        .strip_prefix("0b")
        .or_else(|| cleaned.strip_prefix("0B"))
    {
        return u64::from_str_radix(rest, 2).ok().map(|v| v as i64);
    }
    if let Ok(v) = cleaned.parse::<i64>() {
        return Some(v);
    }
    if let Ok(v) = cleaned.parse::<u64>() {
        return Some(v as i64);
    }
    // A suffix such as `10i64`: keep the digits.
    let digits: String = cleaned.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits
        .parse::<i64>()
        .or_else(|_| digits.parse::<u64>().map(|v| v as i64))
        .ok()
}

fn parse_char(text: &str) -> i64 {
    // One quote at each end, and only one. `trim_end_matches` strips every trailing
    // quote, which turned `'\''` - the quote character itself - into a lone
    // backslash, so `if (c=='\'')` compared against 0 and never matched and
    // `'\''` printed as 0. Fourteen places in the mirror write that literal.
    let inner = text
        .strip_prefix('\'')
        .and_then(|t| t.strip_suffix('\''))
        .unwrap_or(text);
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
            // The lexer accepts `\xNN`, so the value has to be the byte it names
            // and not the letter `x`.
            Some('x') => {
                let hex: String = chars.take(2).collect();
                i64::from_str_radix(&hex, 16).unwrap_or(0)
            }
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

/// Parse knowing which type names the rest of the tree defines.
pub fn parse_with_types(
    tokens: &[Token],
    src: &str,
    types: &HashSet<String>,
) -> (Program, Vec<ParseError>) {
    Parser::new(tokens, src).with_types(types).parse_program()
}

/// All caps, digits and underscores: `SYS_CODE_BP`, `_extern`, `I64`.
fn is_shouty(name: &str) -> bool {
    name.contains('_')
        && name.chars().any(|c| c.is_ascii_uppercase())
        && !name.chars().any(|c| c.is_ascii_lowercase())
}

/// A name with a lower-case letter in it and an upper-case start: `CBlkPool`.
fn is_camel(name: &str) -> bool {
    name.chars()
        .next()
        .map(|c| c.is_ascii_uppercase())
        .unwrap_or(false)
        && name.chars().any(|c| c.is_ascii_lowercase())
}
