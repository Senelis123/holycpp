//! The shape of a HolyC++ translation unit.
//!
//! It is deliberately close to HolyC and not to C: a file is a list of items, and
//! an item may be a declaration, a definition, or a statement. Statements at the
//! top level are legal and run at compile time, which is the difference that
//! makes a C parser unusable here.

use crate::token::{Span, Token};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Program {
    pub items: Vec<Item>,
    /// The signatures of the function pointers this program declares. A call
    /// through a pointer has nowhere else to find the parameter types, and
    /// without them it cannot convert an argument the way a direct call does.
    pub fn_sigs: FnSigs,
}

impl Program {
    /// The parameter list of `ty`, when `ty` is a function pointer this program
    /// declared: `F64 (*p)(F64,F64)` answers `[F64, F64]`.
    pub fn fn_sig(&self, ty: &Type) -> Option<&FnSig> {
        self.fn_sigs.get(ty)
    }
}

/// The parameter list of a function-pointer type.
///
/// A function pointer's parameter list is part of its type, the same way it is in
/// C: `F64 (*)(F64,F64)` and `F64 (*)(I64)` are different types, and only the
/// first accepts a float argument without converting it first.
#[derive(Clone, Debug, PartialEq)]
pub struct FnSig {
    pub params: Vec<Type>,
    /// `...` in the signature. The declared parameters still convert; whatever
    /// follows them does not.
    pub varargs: bool,
}

/// The function-pointer signatures of one program, keyed by the declarator that
/// wrote them.
///
/// They live beside the program instead of inside [`Type`] because a `Type` is
/// worked out in every pass that needs one - a literal's, a cast's, an element's -
/// and only a declarator has a signature to give. What a later pass still holds is
/// the declarator's span, which the parser gives the pointer type it declares, so
/// that is the key.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FnSigs {
    entries: Vec<(Type, FnSig)>,
}

impl FnSigs {
    pub fn insert(&mut self, ty: &Type, sig: FnSig) {
        match self.entries.iter_mut().find(|(t, _)| same_declarator(t, ty)) {
            Some(slot) => slot.1 = sig,
            None => self.entries.push((ty.clone(), sig)),
        }
    }

    /// The signature of `ty`, when `ty` is a function pointer this program declared.
    pub fn get(&self, ty: &Type) -> Option<&FnSig> {
        self.entries
            .iter()
            .find(|(t, _)| same_declarator(t, ty))
            .map(|(_, sig)| sig)
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Take every signature `other` holds, which is what merging two files into one
    /// program has to do as well as concatenating their items.
    pub fn absorb(&mut self, other: &FnSigs) {
        for (ty, sig) in &other.entries {
            self.insert(ty, sig.clone());
        }
    }
}

/// Whether two types name the same declarator. The span of a function-pointer type
/// is the `(` that opened its declarator, so it is unique even when one statement
/// declares two of them: `F64 (*a)(F64), (*b)(I64);`.
fn same_declarator(a: &Type, b: &Type) -> bool {
    a.span == b.span && a.base == b.base && a.pointers == b.pointers
}

#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    Function(Function),
    Decl(VarDecl),
    Class(ClassDef),
    Enum(EnumDef),
    Typedef {
        name: String,
        ty: Type,
        span: Span,
    },
    /// A `#...` line, kept whole. The parser does not act on it yet, and it must
    /// not lose it either: `#define` and `#include` decide what the tokens mean.
    Directive {
        name: String,
        tokens: Vec<Token>,
        span: Span,
    },
    /// Top-level code. HolyC runs this while compiling, so it is an item, not a
    /// mistake.
    Stmt(Stmt),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Function {
    pub name: String,
    /// The file this function came from, filled in when a whole tree is merged
    /// into one program. Two files can define the same class name with different
    /// fields, and the file a function belongs to is what decides which one it
    /// means.
    pub file: String,
    pub ret: Type,
    pub params: Vec<Param>,
    /// `...` in the parameter list. The parser sees it, so it records it here
    /// instead of leaving the checker to guess from an empty last parameter.
    pub varargs: bool,
    /// The names HolyC binds inside a function declared with `...`.
    ///
    /// The caller of a `...` function passes the extra arguments as a count and an
    /// array of pointers, and the body reads them as `argc` and `argv` without
    /// declaring anything. They are not parameters the source wrote, so they sit
    /// beside `params` instead of in it: a call is checked against what was written
    /// and the body sees what the language binds. Filling in the array is the
    /// caller's job, which is why this is data and not a rewrite of the signature.
    pub implicit_params: Vec<Param>,
    /// The number a `_intern` declaration carries: the kernel writes
    /// `public _intern IC_BSF I64 Bsf(I64 x);`, and `IC_BSF` is `0x7E` by the
    /// time the parser sees the declaration. It is recorded because the
    /// declaration states it. What a call to such a routine compiles to is not
    /// established: the corpus's own optimizer treats `IC_BSF` as one of its
    /// opcodes (`Compiler/OptPass012.HC:912`), so nothing reads this yet and a
    /// call stays a plain `call` by name.
    pub interrupt_number: Option<i64>,
    pub body: Option<Stmt>,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Param {
    pub name: String,
    pub ty: Type,
    /// A default value, as in `I64 flags=0`. HolyC fills the missing argument at
    /// the call site, so the default belongs to the declaration.
    pub default: Option<Expr>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct VarDecl {
    pub name: String,
    pub ty: Type,
    pub init: Option<Expr>,
    pub span: Span,
    /// The file this declaration came from, filled in when a tree is merged into
    /// one program. Two files can give the same global name different types - a
    /// class instance `a` in one and a `U8 a` in another - and the file that uses
    /// the name is what decides which one it means.
    pub file: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ClassDef {
    pub name: String,
    /// `extern class CDoc;` says the name is a type without saying what is in it.
    /// The name has to reach every file that uses it, and the declaration must
    /// never stand in for a real definition that has the fields.
    pub forward: bool,
    /// The file this class came from. See `Function::file`.
    pub file: String,
    /// `class MyMass:CMass` names the class it extends.
    pub parent: Option<String>,
    pub fields: Vec<VarDecl>,
    pub is_union: bool,
    /// Half-open ranges of `fields` that came from an anonymous union inside the
    /// class. Those fields share one offset, and forgetting that lays them out one
    /// after another, which compiles and reads the wrong bytes.
    pub union_groups: Vec<(usize, usize)>,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct EnumDef {
    pub name: Option<String>,
    pub variants: Vec<EnumVariant>,
    pub span: Span,
}

/// One constant of an `enum`. The value is `None` for `enum {A, B}`, where HolyC
/// counts on from the one before, and `Some(expr)` for `enum {A = 1<<4}`.
#[derive(Clone, Debug, PartialEq)]
pub struct EnumVariant {
    pub name: String,
    pub value: Option<Expr>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Type {
    /// `I64`, `U8`, `F64`, or the name of a class, union or typedef.
    pub base: String,
    pub pointers: u32,
    pub array: Option<usize>,
    /// The dimensions after the first, innermost last: `I64 a[4][6]` is
    /// `array: Some(4)` and `more: [6]`. One slot was not enough, and a second
    /// dimension that vanishes turns an array of pointers into a plain pointer:
    /// `Panel *panels[Y][X]` read as `Panel *panels`, so `panels[y][x]` came out
    /// as the class instead of a pointer to it.
    pub more: Vec<usize>,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Stmt {
    Block(Vec<Stmt>),
    Expr(Expr),
    Decl(VarDecl),
    If {
        cond: Expr,
        then: Box<Stmt>,
        otherwise: Option<Box<Stmt>>,
    },
    While {
        cond: Expr,
        body: Box<Stmt>,
    },
    DoWhile {
        body: Box<Stmt>,
        cond: Expr,
    },
    For {
        init: Option<Box<Stmt>>,
        cond: Option<Expr>,
        step: Option<Expr>,
        body: Box<Stmt>,
    },
    Switch {
        scrutinee: Expr,
        body: Box<Stmt>,
    },
    Case(Expr),
    /// `case:` with no value is not the default arm: HolyC takes one more than the
    /// case before it, and zero when there is none. `Demo/NullCase.HC` says so in a
    /// comment, and reading it as `default` made four arms of one switch share a label.
    CaseAuto,
    /// `case 1...5:` matches any value in the range, both ends included.
    CaseRange(Expr, Expr),
    Default,
    Break,
    Continue,
    Return(Option<Expr>),
    Goto(String),
    Label(String, Box<Stmt>),
    /// `asm { ... }`: the tokens are kept verbatim for the backend to hand to the
    /// assembler, because rewriting them would change what the program does.
    Asm(Vec<Token>),
    Directive {
        name: String,
        tokens: Vec<Token>,
        span: Span,
    },
    Empty,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Expr {
    Int(i64),
    Float(f64),
    Str(String),
    Char(i64),
    Ident(String),
    Bool(bool),
    Null,
    /// A `{...}` initializer list, as in `Complex zeros[4]={{1.0,0}}`.
    Init(Vec<Expr>),
    /// `a, b, c` as one expression. HolyC uses it for the print statement:
    /// a statement that begins with a string literal and a comma prints.
    Comma(Vec<Expr>),
    /// Text that is written next to other text and joins it: a macro that expands
    /// to a string, followed by a literal, as in `PopUpCancelOk(ST_WARN_ST "x")`.
    Concat(Vec<Expr>),
    /// An argument the caller left out: `FileFind("~/x",,FUF_JUST_DIRS)`. HolyC
    /// allows it and fills the default, so the parser keeps the hole.
    Missing,
    /// A `$...$` DolDoc command used as a value.
    DolDoc(String),
    Unary {
        op: UnOp,
        expr: Box<Expr>,
    },
    Binary {
        op: BinOp,
        lhs: Box<Expr>,
        rhs: Box<Expr>,
    },
    Assign {
        op: AssignOp,
        lhs: Box<Expr>,
        rhs: Box<Expr>,
    },
    Ternary {
        cond: Box<Expr>,
        then: Box<Expr>,
        otherwise: Box<Expr>,
    },
    Call {
        callee: Box<Expr>,
        args: Vec<Expr>,
    },
    Index {
        base: Box<Expr>,
        index: Box<Expr>,
    },
    Member {
        base: Box<Expr>,
        name: String,
        arrow: bool,
    },
    Cast {
        ty: Type,
        expr: Box<Expr>,
    },
    SizeofType(Type),
    SizeofExpr(Box<Expr>),
    Postfix {
        expr: Box<Expr>,
        increment: bool,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnOp {
    Neg,
    Pos,
    Not,
    BitNot,
    Deref,
    AddrOf,
    PreInc,
    PreDec,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Pow,
    Shl,
    Shr,
    Lt,
    Le,
    Gt,
    Ge,
    Eq,
    Ne,
    BitAnd,
    BitXor,
    BitOr,
    And,
    Or,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AssignOp {
    Assign,
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Shl,
    Shr,
    BitAnd,
    BitXor,
    BitOr,
}
