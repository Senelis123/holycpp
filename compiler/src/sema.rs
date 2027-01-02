//! The semantic pass: names, signatures and the checks that a syntax tree alone
//! cannot make.
//!
//! It runs in two passes. The first collects what the file defines: classes and
//! their fields, function signatures, globals. The second walks the bodies and
//! checks what the first pass made checkable.
//!
//! It is deliberately conservative about names it has never seen. A TempleOS file
//! is a fragment: `#include` pulls in headers this compiler does not expand yet, so
//! an unknown name is not an error, it is a name from a header. Only contradictions
//! the file itself proves are reported: a call to a function defined here with the
//! wrong number of arguments, a field that a class defined here does not have, a
//! `break` outside a loop, a `case` outside a switch, two definitions of one
//! function.

use std::collections::HashMap;

use crate::ast::*;
use crate::token::Span;

#[derive(Clone, Debug, PartialEq)]
pub struct SemaError {
    pub message: String,
    pub span: Span,
}

impl std::fmt::Display for SemaError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}:{}: {}",
            self.span.start.line, self.span.start.column, self.message
        )
    }
}

#[derive(Clone, Debug, Default)]
pub struct Stats {
    pub functions: usize,
    pub classes: usize,
    pub globals: usize,
    pub calls_checked: usize,
    pub members_checked: usize,
    pub unresolved_names: usize,
    /// The unresolved names themselves, with how often each was seen. A count says
    /// how much is missing; the names say whether it is missing from the corpus or
    /// from the front end, which is the question worth answering.
    pub unresolved: std::collections::HashMap<String, usize>,
    /// What a strict argument-type check would flag, in three buckets: a class
    /// where another class is expected, a class where a scalar is expected, and a
    /// scalar where a class is expected. Counted, never reported as an error: the
    /// corpus answers 6214 of them and every sample is a TempleOS idiom (a class
    /// whose first field is another class passed as that class, a class pointer
    /// passed where `U8 *` is expected), so enforcing this would fail real code.
    /// The count is here so the claim can be re-measured instead of believed.
    pub strict_types: [usize; 3],
}

#[derive(Clone, Debug)]
pub struct FnSig {
    pub params: Vec<Type>,
    /// How many arguments may be left out, because the parameters have defaults.
    pub optional: usize,
    /// Other arities seen for the same name: `(parameters, optional)`. TempleOS
    /// declares a function more than once with different parameter lists, and a
    /// call is legal when it fits any of them.
    pub other_arities: Vec<(usize, usize)>,
    pub varargs: bool,
    pub ret: Type,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct ClassInfo {
    pub fields: HashMap<String, Type>,
    pub parent: Option<String>,
    pub span: Span,
    /// The file this class was defined in. Six classes in the corpus share the
    /// name `MySpring` and two share `MyMass`, with different fields, so a class
    /// name alone does not say what a field access means.
    pub file: String,
}

#[derive(Clone, Debug)]
pub enum Symbol {
    Function(FnSig),
    Class(ClassInfo),
    Global(Type),
    Typedef(Type),
}

pub struct Sema {
    /// The parameter lists of the function-pointer types this program declares.
    /// A call through a pointer needs them for the same reason a direct call does:
    /// without the arity there is nothing to check and no return type to answer.
    fn_sigs: crate::ast::FnSigs,
    /// Names whose only definition so far came from the rest of the tree, so the
    /// file's own definition replaces them instead of colliding with them.
    from_prelude: std::collections::HashSet<String>,
    symbols: HashMap<String, Symbol>,
    /// Every definition of each class name, kept instead of collapsed: the file a
    /// function belongs to decides which one its member access means.
    class_variants: HashMap<String, Vec<ClassInfo>>,
    /// Every definition of each global name, with the file it came from. `a` is a
    /// `SpanAnimateStruct` in `Span.HH` and a `U8` elsewhere in the tree, and the
    /// file that reads the name is what decides which one it means.
    global_variants: HashMap<String, Vec<(String, Type)>>,
    /// Functions declared with no body and no parameters: `U0 CleanUp();` in a
    /// header says nothing about what a call passes, the way C's empty parameter
    /// list is "unspecified" rather than "none". Checking such a call against zero
    /// parameters refused 25 calls in the corpus that the language allows.
    unprototyped: std::collections::HashSet<String>,
    /// Every definition of each function name, with its file: many files define
    /// their own `Init`, and a call in one of them means that file's `Init`, not
    /// whichever was merged last.
    function_variants: HashMap<String, Vec<(String, FnSig)>>,
    /// The file the item being checked came from, so a member access can ask for
    /// the class its own file defines before one from elsewhere in the tree.
    current_file: String,
    errors: Vec<SemaError>,
    stats: Stats,
    /// Loop depth and switch depth, so `break` and `case` can be placed.
    loops: usize,
    switches: usize,
    /// Names the body being checked introduces: parameters and locals. They are
    /// what make `p->field` checkable at all.
    locals: HashMap<String, Type>,
    /// The span of the function being checked, used for statements that carry no
    /// span of their own. A diagnostic that points at the function is honest; one
    /// that points at nothing is not.
    current: Span,
}

impl Default for Sema {
    fn default() -> Self {
        Sema::new()
    }
}

impl Sema {
    pub fn new() -> Self {
        Sema {
            fn_sigs: crate::ast::FnSigs::default(),
            symbols: HashMap::new(),
            class_variants: HashMap::new(),
            global_variants: HashMap::new(),
            unprototyped: std::collections::HashSet::new(),
            function_variants: HashMap::new(),
            current_file: String::new(),
            errors: Vec::new(),
            stats: Stats::default(),
            loops: 0,
            switches: 0,
            locals: HashMap::new(),
            current: Span::default(),
            from_prelude: std::collections::HashSet::new(),
        }
    }

    pub fn errors(&self) -> &[SemaError] {
        &self.errors
    }

    pub fn stats(&self) -> &Stats {
        &self.stats
    }

    pub fn symbols(&self) -> &HashMap<String, Symbol> {
        &self.symbols
    }

    fn error(&mut self, span: Span, message: impl Into<String>) {
        self.errors.push(SemaError {
            message: message.into(),
            span,
        });
    }

    pub fn check(self, program: &Program) -> (Stats, Vec<SemaError>) {
        self.check_with(program, &[])
    }

    /// Check a file that is compiled on its own but is not alone: the rest of the
    /// tree supplies the names it may use. Only the file's own items are checked;
    /// the prelude is there for its classes, signatures and globals, so
    /// `class MyMass:CMass` can still see the fields of a `CMass` from a header.
    pub fn check_with(
        mut self,
        program: &Program,
        prelude: &[&Program],
    ) -> (Stats, Vec<SemaError>) {
        self.fn_sigs.absorb(&program.fn_sigs);
        for p in prelude {
            self.fn_sigs.absorb(&p.fn_sigs);
            for item in &p.items {
                self.collect(item);
                if let Item::Function(f) = item {
                    self.from_prelude.insert(f.name.clone());
                }
            }
        }
        for item in &program.items {
            self.collect(item);
        }
        for item in &program.items {
            match item {
                Item::Function(f) => {
                    if let Some(body) = &f.body {
                        self.current = f.span;
                        self.current_file = f.file.clone();
                        // The parameters the source wrote, then the names HolyC
                        // binds for `...`: a body that reads `argc` is reading a
                        // declared name, not an unresolved one.
                        self.locals = f
                            .params
                            .iter()
                            .chain(f.implicit_params.iter())
                            .filter(|p| !p.name.is_empty())
                            .map(|p| (p.name.clone(), p.ty.clone()))
                            .collect();
                        self.stmt(body);
                        self.locals.clear();
                    }
                }
                Item::Stmt(s) => self.stmt(s),
                Item::Decl(d) => {
                    if let Some(init) = &d.init {
                        self.expr(init);
                    }
                }
                _ => {}
            }
        }
        (self.stats, self.errors)
    }

    // ---- pass one: what the file defines ---------------------------------

    /// How far a definition's file sits from the using file, counted upwards from
    /// the using file's own directory: 0 for the file itself, 1 for its directory,
    /// 2 for the parent, and so on. `None` when the definition is in no directory
    /// above the using file at all.
    ///
    /// The ancestor walk matters because an app puts its shared globals in the app
    /// directory and its pieces in subdirectories: `Apps/ToTheFront/AIs/Human.HC`
    /// means the `Unit` in `Apps/ToTheFront/TTFGlbls.HC`, and asking only for the
    /// same directory left it with `Demo/Games/TreeCheckers.HC`'s `Unit`, which has
    /// eight fields instead of twenty.
    fn distance_from(&self, file: &str) -> Option<usize> {
        if file.is_empty() {
            return None;
        }
        if file == self.current_file {
            return Some(0);
        }
        let dir = |path: &str| {
            std::path::Path::new(path)
                .parent()
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_default()
        };
        let theirs = dir(file);
        let mut mine = dir(&self.current_file);
        let mut up = 1usize;
        loop {
            if mine == theirs {
                return Some(up);
            }
            match std::path::Path::new(&mine).parent() {
                Some(p) if !p.as_os_str().is_empty() => {
                    mine = p.to_string_lossy().into_owned();
                    up += 1;
                }
                _ => return None,
            }
        }
    }

    /// The class a member access means: the one defined in the same file, else the
    /// one in the nearest directory above it, else any of them. TempleOS has one
    /// namespace and no cross-file rule, and in practice a file that uses `MyMass`
    /// means the `MyMass` written beside it, so the using file wins.
    fn class_for(&self, name: &str) -> Option<ClassInfo> {
        // A builtin type is not a class, whatever the tree says. `KernelA.HH` writes
        // `U32i union U32 { ... };` for each width, which is a global variable of an
        // anonymous union whose tag reuses the builtin's name, and the tag was read
        // as `class U32`. That phantom class then answered member access on a plain
        // `U32` value: `text.font` on a `U32 text[...]` array came out as
        // `U32 has no field font` instead of an unresolved member.
        if is_builtin_type_name(name) {
            return None;
        }
        let variants = self.class_variants.get(name)?;
        if variants.len() == 1 {
            return variants.first().cloned();
        }
        variants
            .iter()
            .filter_map(|c| self.distance_from(&c.file).map(|d| (d, c)))
            .min_by_key(|(d, _)| *d)
            .map(|(_, c)| c.clone())
            // With no file to go on, the last definition still wins, which is what
            // the single-symbol table did before the variants were kept.
            .or_else(|| variants.last().cloned())
    }

    /// The global a name means: the one declared in the same file, else the one in
    /// the nearest directory above it, else the last declaration, which is what the
    /// single symbol table gave before the variants were kept.
    fn global_for(&self, name: &str) -> Option<Type> {
        let variants = self.global_variants.get(name)?;
        if variants.len() == 1 {
            return variants.first().map(|(_, ty)| ty.clone());
        }
        variants
            .iter()
            .find(|(file, _)| !file.is_empty() && *file == self.current_file)
            // The kernel's globals are in every program: TempleOS compiles each
            // program inside the running system, against the kernel's symbol
            // table, so `Kernel/KGlbls.HC`'s `CTextGlbls text` is visible to a
            // demo that includes nothing at all, while another program's global
            // of the same name is not visible to it. `Demo/Games/CharDemo.HC`
            // means the kernel's `text`, and `Demo/Games/Maze.HC` declares a
            // `U32 text[TEXT_ROWS][TEXT_COLS]` beside it.
            .or_else(|| variants.iter().find(|(file, _)| is_shared_global(file)))
            .or_else(|| {
                variants
                    .iter()
                    .filter_map(|v| self.distance_from(&v.0).map(|d| (d, v)))
                    .min_by_key(|(d, _)| *d)
                    .map(|(_, v)| v)
            })
            .or_else(|| variants.last())
            .map(|(_, ty)| ty.clone())
    }

    /// The function a call means: the one defined in the same file, else in the
    /// nearest directory, else the last definition.
    fn function_for(&self, name: &str) -> Option<FnSig> {
        let variants = self.function_variants.get(name)?;
        if variants.len() == 1 {
            return variants.first().map(|(_, sig)| sig.clone());
        }
        variants
            .iter()
            .filter_map(|(file, sig)| self.distance_from(file).map(|d| (d, sig)))
            // Two declarations of one function can disagree about its defaults:
            // `I64 Add(I64 a,I64 b=B,I64 c=2);` and then the body's own
            // `I64 Add(I64 a,I64 b,I64 c)`. Defaults are a property of the function,
            // so at the same distance the declaration that carries them answers the
            // call; taking the last one made `Add(0)` a call with too few arguments.
            .min_by(|(left_d, left), (right_d, right)| {
                left_d.cmp(right_d).then(right.optional.cmp(&left.optional))
            })
            .map(|(_, sig)| sig.clone())
            .or_else(|| variants.iter().map(|(_, sig)| sig).max_by_key(|sig| sig.optional).cloned())
    }

    /// `offset(CFoo.bar)`: the byte offset of a field, one of HolyC's builtins.
    /// The argument is a class name and a field, not a value. Returns the type the
    /// call has, or `None` when the shape is something else and the call should be
    /// checked the ordinary way.
    fn field_offset_call(&mut self, callee: &Expr, args: &[Expr]) -> Option<Type> {
        let Expr::Ident(name) = callee else {
            return None;
        };
        if name != "offset" || args.len() != 1 {
            return None;
        }
        let Expr::Member {
            base,
            name: field,
            arrow: false,
        } = &args[0]
        else {
            return None;
        };
        let Expr::Ident(class_name) = &**base else {
            return None;
        };
        let mut current = Some(self.class_for(class_name)?);
        let mut depth = 0;
        let mut unknown_parent = false;
        while let Some(class) = current {
            if class.fields.contains_key(field) {
                self.stats.calls_checked += 1;
                return Some(Type::named("I64", Span::default()));
            }
            depth += 1;
            if depth > 16 {
                break;
            }
            match class.parent.as_ref() {
                None => current = None,
                Some(p) => match self.class_for(p) {
                    Some(parent) => current = Some(parent),
                    // The base class is not in this compilation, so the fields the
                    // class inherits are unknown and the miss proves nothing.
                    None => {
                        unknown_parent = true;
                        current = None;
                    }
                },
            }
        }
        if unknown_parent {
            return Some(Type::named("I64", Span::default()));
        }
        self.error(
            Span::default(),
            format!("{} has no field {}", class_name, field),
        );
        Some(Type::named("I64", Span::default()))
    }

    fn collect(&mut self, item: &Item) {
        match item {
            Item::Function(f) => {
                let optional = f.params.iter().filter(|p| p.default.is_some()).count();
                let varargs = f.varargs;
                let sig = FnSig {
                    params: f.params.iter().map(|p| p.ty.clone()).collect(),
                    optional,
                    other_arities: Vec::new(),
                    varargs,
                    ret: f.ret.clone(),
                    span: f.span,
                };
                self.stats.functions += 1;
                if f.body.is_none() && f.params.is_empty() && !f.varargs {
                    self.unprototyped.insert(f.name.clone());
                }
                if let Some(Symbol::Function(existing)) = self.symbols.get(&f.name) {
                    // Two definitions with the same name are only a problem when they
                    // are both definitions, which the parser has already decided.
                    // Two files may each define `Init` for their own app, and
                    // TempleOS compiles one file at a time, so that is not a
                    // collision: the call resolves to the caller's own definition.
                    // Only two definitions in the SAME file are a real clash.
                    let same_file = self
                        .function_variants
                        .get(&f.name)
                        .map(|seen| {
                            seen.iter().any(|(file, _)| {
                                !file.is_empty() && *file == f.file
                            })
                        })
                        .unwrap_or(false);
                    if f.body.is_some()
                        && existing.params.len() != sig.params.len()
                        && !self.from_prelude.contains(&f.name)
                        && same_file
                    {
                        self.error(
                            f.span,
                            format!(
                                "{} is defined twice with different numbers of parameters",
                                f.name
                            ),
                        );
                    }
                }
                // A prototype without defaults can follow the definition, and the
                // last one used to win, which turned every `Lex(lx)` into a call
                // with too few arguments. The defaults are a property of the
                // function, so keep the larger count.
                let mut sig = sig;
                // Recorded after the collision check, so the check sees only the
                // definitions that came before this one.
                self.function_variants
                    .entry(f.name.clone())
                    .or_default()
                    .push((f.file.clone(), sig.clone()));
                if let Some(Symbol::Function(existing)) = self.symbols.get(&f.name) {
                    if existing.params.len() == sig.params.len() {
                        sig.optional = sig.optional.max(existing.optional);
                    } else {
                        sig.other_arities = existing.other_arities.clone();
                        sig.other_arities
                            .push((existing.params.len(), existing.optional));
                    }
                }
                self.from_prelude.remove(&f.name);
                self.symbols.insert(f.name.clone(), Symbol::Function(sig));
            }
            Item::Class(c) => {
                // A forward declaration names a type and nothing else: it is kept
                // as a symbol so the name resolves, but never as a variant, so it
                // cannot stand in for the definition that has the fields.
                if c.forward {
                    if !c.name.is_empty() && !self.symbols.contains_key(&c.name) {
                        self.symbols.insert(
                            c.name.clone(),
                            Symbol::Class(ClassInfo {
                                fields: HashMap::new(),
                                parent: c.parent.clone(),
                                span: c.span,
                                file: c.file.clone(),
                            }),
                        );
                    }
                    return;
                }
                let mut fields = HashMap::new();
                for field in &c.fields {
                    fields.insert(field.name.clone(), field.ty.clone());
                }
                self.stats.classes += 1;
                if !c.name.is_empty() {
                    let info = ClassInfo {
                        fields,
                        parent: c.parent.clone(),
                        span: c.span,
                        file: c.file.clone(),
                    };
                    self.class_variants
                        .entry(c.name.clone())
                        .or_default()
                        .push(info.clone());
                    self.symbols.insert(c.name.clone(), Symbol::Class(info));
                }
            }
            Item::Enum(e) => {
                if let Some(name) = &e.name {
                    self.symbols
                        .insert(name.clone(), Symbol::Typedef(Type::named("I64", e.span)));
                }
            }
            Item::Typedef { name, ty, .. } => {
                self.symbols
                    .insert(name.clone(), Symbol::Typedef(ty.clone()));
            }
            Item::Decl(d) => {
                self.stats.globals += 1;
                self.global_variants
                    .entry(d.name.clone())
                    .or_default()
                    .push((d.file.clone(), d.ty.clone()));
                self.symbols
                    .insert(d.name.clone(), Symbol::Global(d.ty.clone()));
            }
            Item::Stmt(_) | Item::Directive { .. } => {}
        }
    }

    // ---- pass two: the bodies --------------------------------------------

    fn stmt(&mut self, stmt: &Stmt) {
        match stmt {
            Stmt::Block(list) => {
                for s in list {
                    self.stmt(s);
                }
            }
            Stmt::Expr(e) => {
                self.expr(e);
            }
            Stmt::Decl(d) => {
                if let Some(init) = &d.init {
                    self.expr(init);
                }
                if !d.name.is_empty() {
                    self.locals.insert(d.name.clone(), d.ty.clone());
                }
            }
            Stmt::If {
                cond,
                then,
                otherwise,
            } => {
                self.expr(cond);
                self.stmt(then);
                if let Some(o) = otherwise {
                    self.stmt(o);
                }
            }
            Stmt::While { cond, body } => {
                self.expr(cond);
                self.loops += 1;
                self.stmt(body);
                self.loops -= 1;
            }
            Stmt::DoWhile { body, cond } => {
                self.loops += 1;
                self.stmt(body);
                self.loops -= 1;
                self.expr(cond);
            }
            Stmt::For {
                init,
                cond,
                step,
                body,
            } => {
                if let Some(init) = init {
                    self.stmt(init);
                }
                if let Some(cond) = cond {
                    self.expr(cond);
                }
                if let Some(step) = step {
                    self.expr(step);
                }
                self.loops += 1;
                self.stmt(body);
                self.loops -= 1;
            }
            Stmt::Switch { scrutinee, body } => {
                self.expr(scrutinee);
                self.switches += 1;
                self.stmt(body);
                self.switches -= 1;
            }
            Stmt::Case(e) => {
                if self.switches == 0 {
                    self.error(span_of_expr(e), "case outside a switch");
                }
                self.expr(e);
            }
            Stmt::CaseAuto => {
                if self.switches == 0 {
                    self.error(Span::default(), "case outside a switch");
                }
            }
            Stmt::CaseRange(low, high) => {
                if self.switches == 0 {
                    self.error(span_of_expr(low), "case outside a switch");
                }
                self.expr(low);
                self.expr(high);
            }
            Stmt::Default => {
                if self.switches == 0 {
                    self.error(self.current, "default outside a switch");
                }
            }
            Stmt::Break => {
                if self.loops == 0 && self.switches == 0 {
                    self.error(self.current, "break outside a loop or switch");
                }
            }
            Stmt::Continue => {
                if self.loops == 0 {
                    self.error(self.current, "continue outside a loop");
                }
            }
            Stmt::Return(value) => {
                if let Some(v) = value {
                    self.expr(v);
                }
            }
            Stmt::Label(_, inner) => self.stmt(inner),
            Stmt::Asm(_) | Stmt::Directive { .. } | Stmt::Goto(_) | Stmt::Empty => {}
        }
    }

    /// The type of an expression, when this pass can name it. `None` means "not
    /// known here", which is not an error: the name may come from a header.
    fn expr(&mut self, expr: &Expr) -> Option<Type> {
        match expr {
            Expr::Int(_) => Some(Type::named("I64", Span::default())),
            Expr::Float(_) => Some(Type::named("F64", Span::default())),
            Expr::Char(_) => Some(Type::named("I64", Span::default())),
            Expr::Bool(_) => Some(Type::named("Bool", Span::default())),
            Expr::Str(_) | Expr::DolDoc(_) => {
                Some(Type::pointer_to(Type::named("U8", Span::default())))
            }
            Expr::Null => Some(Type::pointer_to(Type::named("U0", Span::default()))),
            Expr::Missing => None,
            Expr::Ident(name) => {
                match self
                    .locals
                    .get(name)
                    .cloned()
                    .or_else(|| self.global_for(name))
                    .or_else(|| match self.symbols.get(name) {
                        Some(Symbol::Typedef(ty)) => Some(ty.clone()),
                        Some(Symbol::Function(sig)) => Some(sig.ret.clone()),
                        _ => None,
                    }) {
                    Some(ty) => Some(ty),
                    None => {
                        if !self.symbols.contains_key(name) {
                            self.stats.unresolved_names += 1;
                            *self.stats.unresolved.entry(name.clone()).or_insert(0) += 1;
                        }
                        None
                    }
                }
            }

            Expr::Unary { op, expr: inner } => {
                let ty = self.expr(inner);
                match op {
                    UnOp::AddrOf => ty.map(Type::pointer_to),
                    UnOp::Deref => ty.and_then(|t| {
                        if t.pointers > 0 {
                            let mut t = t;
                            t.pointers -= 1;
                            Some(t)
                        } else {
                            None
                        }
                    }),
                    UnOp::Not => Some(Type::named("Bool", Span::default())),
                    _ => ty,
                }
            }
            Expr::Binary { op, lhs, rhs } => {
                let l = self.expr(lhs);
                let r = self.expr(rhs);
                match op {
                    BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge | BinOp::Eq | BinOp::Ne => {
                        Some(Type::named("Bool", Span::default()))
                    }
                    _ => l.or(r),
                }
            }
            Expr::Assign { lhs, rhs, .. } => {
                self.expr(lhs);
                self.expr(rhs)
            }
            Expr::Ternary {
                cond,
                then,
                otherwise,
            } => {
                self.expr(cond);
                let t = self.expr(then);
                let o = self.expr(otherwise);
                t.or(o)
            }
            Expr::Call { callee, args } => {
                // `offset(CDocBin.end)` is HolyC's field-offset builtin. Its
                // argument names a class and one of its fields, not a value, so
                // the ordinary pass counted both `offset` and `CDocBin` as names
                // nobody defined. The backend already answers it with the byte
                // offset; only the checker was in the dark.
                if let Some(ty) = self.field_offset_call(callee, args) {
                    return Some(ty);
                }
                let mut arg_types: Vec<Option<Type>> = Vec::new();
                for a in args {
                    arg_types.push(self.expr(a));
                }
                if let Expr::Ident(name) = &**callee {
                    let given = args.iter().filter(|a| !matches!(a, Expr::Missing)).count();
                    // The file's own definition first, but a name that is not a
                    // function at all still has to be reported as such.
                    // A local function pointer shadows anything outside the body:
                    // `F64 (*fp)(F64)=Twice;` then `fp(1.5)` calls through the
                    // pointer even when another file declares a global `fp`.
                    let target = match self.locals.get(name).cloned() {
                        Some(ty) => Some(Symbol::Global(ty)),
                        None => match self.function_for(name) {
                            Some(sig) => Some(Symbol::Function(sig)),
                            None => self.symbols.get(name).cloned(),
                        },
                    };
                    match target {
                        Some(Symbol::Function(sig)) => {
                            self.stats.calls_checked += 1;
                            for (i, at) in arg_types.iter().enumerate() {
                                let (Some(at), Some(pt)) = (at, sig.params.get(i)) else {
                                    continue;
                                };
                                let a_class = self.class_for(&at.base).is_some();
                                let p_class = self.class_for(&pt.base).is_some();
                                match (a_class, p_class) {
                                    (true, true) if at.base != pt.base => {
                                        self.stats.strict_types[0] += 1
                                    }
                                    (true, false) => self.stats.strict_types[1] += 1,
                                    (false, true) => self.stats.strict_types[2] += 1,
                                    _ => {}
                                }
                            }
                            let mut arities = vec![(sig.params.len(), sig.optional)];
                            arities.extend(sig.other_arities.iter().copied());
                            let fits = arities.iter().any(|(params, optional)| {
                                given >= params.saturating_sub(*optional) && given <= *params
                            });
                            let required = sig.params.len().saturating_sub(sig.optional);
                            let unspecified = sig.params.is_empty()
                                && self.unprototyped.contains(name);
                            if !sig.varargs && !fits && !unspecified {
                                self.error(
                                    sig.span,
                                    format!(
                                        "{} takes {} to {} arguments, {} given",
                                        name,
                                        required,
                                        sig.params.len(),
                                        given
                                    ),
                                );
                            }
                            Some(sig.ret.clone())
                        }
                        Some(Symbol::Global(ty)) => {
                            // A function pointer called through its own name:
                            // `F64 (*fp)(F64)=Twice;` then `fp(1.5)`. The parameter
                            // list is part of the declarator, so the call checks its
                            // arguments the way a direct call does and answers the
                            // return type the pointer points at. Without this the
                            // variable read as "not a function" and ten of the
                            // project's own examples stopped at the type check.
                            // A typedef can name the pointer type:
                            // `typedef F64 (*Fp)(F64);` then `Fp fp=Twice; fp(1.5);`.
                            // The variable's type is the typedef's name, so the
                            // signature is found through it, and the return type is the
                            // one the typedef's declarator points at.
                            let through_typedef = match self.symbols.get(&ty.base) {
                                Some(Symbol::Typedef(inner)) => Some(inner.clone()),
                                _ => None,
                            };
                            let found = self
                                .fn_sigs
                                .get(&ty)
                                .cloned()
                                .map(|sig| (sig, ty.clone()))
                                .or_else(|| {
                                    through_typedef.as_ref().and_then(|inner| {
                                        self.fn_sigs
                                            .get(inner)
                                            .cloned()
                                            .map(|sig| (sig, inner.clone()))
                                    })
                                });
                            match found {
                                Some((sig, behind)) => {
                                    self.stats.calls_checked += 1;
                                    let required = sig.params.len();
                                    if !sig.varargs && given != required {
                                        self.error(
                                            span_of_expr(callee),
                                            format!(
                                                "{} takes {} arguments, {} given",
                                                name, required, given
                                            ),
                                        );
                                    }
                                    let mut ret = behind;
                                    ret.pointers = ret.pointers.saturating_sub(1);
                                    Some(ret)
                                }
                                None => {
                                    self.error(
                                        span_of_expr(callee),
                                        format!("{} is not a function", name),
                                    );
                                    None
                                }
                            }
                        }
                        Some(Symbol::Typedef(_)) => {
                            self.error(span_of_expr(callee), format!("{} is not a function", name));
                            None
                        }
                        _ => {
                            self.stats.unresolved_names += 1;
                            *self.stats.unresolved.entry(name.clone()).or_insert(0) += 1;
                            None
                        }
                    }
                } else {
                    self.expr(callee)
                }
            }
            Expr::Index { base, index } => {
                let b = self.expr(base);
                self.expr(index);
                b.and_then(|t| {
                    if t.pointers > 0 {
                        let mut t = t;
                        t.pointers -= 1;
                        Some(t)
                    } else if t.array.is_some() {
                        let mut t = t;
                        t.array = None;
                        Some(t)
                    } else {
                        None
                    }
                })
            }
            Expr::Member { base, name, arrow } => {
                let b = self.expr(base);
                let base_type = match b {
                    Some(t) if *arrow && t.pointers > 0 => {
                        let mut t = t;
                        t.pointers -= 1;
                        Some(t)
                    }
                    other => other,
                };
                if let Some(t) = base_type {
                    if t.pointers == 0 {
                        if let Some(info) = self.class_for(&t.base) {
                            self.stats.members_checked += 1;
                            // `class MyMass:CMass` inherits the parent's fields, so a
                            // miss here is only a miss once the parents are asked too.
                            // A parent class that is not in this compilation (its header
                            // was not included) ends the walk with the field set unknown,
                            // and then the miss proves nothing: the field is counted as an
                            // unresolved name, the way every other name from a missing
                            // header is, instead of failing the file.
                            let mut current = Some(info.clone());
                            let mut depth = 0;
                            let mut unknown_parent = false;
                            while let Some(class) = current {
                                if let Some(ty) = class.fields.get(name) {
                                    return Some(ty.clone());
                                }
                                depth += 1;
                                if depth > 16 {
                                    break;
                                }
                                match class.parent.as_ref() {
                                    None => current = None,
                                    Some(p) => match self.class_for(p) {
                                        Some(parent) => current = Some(parent),
                                        None => {
                                            unknown_parent = true;
                                            current = None;
                                        }
                                    },
                                }
                            }
                            if unknown_parent {
                                let key = format!("{}.{}", t.base, name);
                                self.stats.unresolved_names += 1;
                                *self.stats.unresolved.entry(key).or_insert(0) += 1;
                                return None;
                            }
                            self.error(info.span, format!("{} has no field {}", t.base, name));
                            return None;
                        }
                    }
                }
                None
            }
            Expr::Cast { ty, expr: inner } => {
                self.expr(inner);
                Some(ty.clone())
            }
            Expr::SizeofType(_) => Some(Type::named("I64", Span::default())),
            Expr::SizeofExpr(inner) => {
                self.expr(inner);
                Some(Type::named("I64", Span::default()))
            }
            Expr::Postfix { expr: inner, .. } => self.expr(inner),
            Expr::Init(list) | Expr::Comma(list) | Expr::Concat(list) => {
                let mut last = None;
                for e in list {
                    last = self.expr(e);
                }
                last
            }
        }
    }
}

impl Type {
    pub fn named(base: impl Into<String>, span: Span) -> Type {
        Type {
            base: base.into(),
            pointers: 0,
            array: None,
            more: Vec::new(),
            span,
        }
    }

    pub fn pointer_to(mut inner: Type) -> Type {
        inner.pointers += 1;
        inner.array = None;
        inner
    }
}

/// Whether a file holds the globals every program sees. `Kernel/KGlbls.HC` declares
/// the kernel's own, and `Kernel/KernelC.HH` repeats them as `extern`. `StartOS.HC`
/// is deliberately not included: it pulls in the build scripts too, and their
/// globals are not the kernel's.
/// The names HolyC gives its own types. A class cannot have one of these names: a
/// declaration that looks like it does is a union tag or a typedef written short.
fn is_builtin_type_name(name: &str) -> bool {
    matches!(
        name,
        "U0" | "U8" | "U16" | "U32" | "U64" | "I8" | "I16" | "I32" | "I64" | "F64" | "Bool"
    )
}

fn is_shared_global(file: &str) -> bool {
    // The kernel's globals are in every program, because a program compiles inside
    // the running system, so a name the kernel defines beats a neighbour's. The
    // path may be relative (`Kernel/KGlbls.HC`), prefixed (`./Kernel/...`) or
    // absolute (`/somewhere/TempleOSCD/Kernel/KGlbls.HC`): what says "kernel" is a
    // path component named `Kernel`, not how the tree was named on the command
    // line. Checking only the leading `Kernel/` made the rule silently switch
    // itself off for an absolute path, and `Demo/Games/Maze.HC`'s `U32 text[...]`
    // then beat `Kernel/KGlbls.HC`'s `CTextGlbls text` in the very files that
    // needed it: `U32 has no field font`.
    file.split(['/', '\\'])
        .any(|part| part == "Kernel")
}

fn span_of_expr(expr: &Expr) -> Span {
    match expr {
        Expr::Ident(_) => Span::default(),
        Expr::Cast { ty, .. } => ty.span,
        _ => Span::default(),
    }
}

/// Check one program.
pub fn check(program: &Program) -> (Stats, Vec<SemaError>) {
    Sema::new().check(program)
}

/// Check one program against the names of the rest of the tree.
pub fn check_with(program: &Program, prelude: &[&Program]) -> (Stats, Vec<SemaError>) {
    Sema::new().check_with(program, prelude)
}
