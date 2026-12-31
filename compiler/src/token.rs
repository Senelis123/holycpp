//! Tokens of the HolyC++ surface, and where they came from.
//!
//! The set is the original HolyC set plus the additions the plan names. Every
//! token carries its span so that a diagnostic can point at a line and column
//! instead of a byte offset.

/// A position in a source file, one-based, as an editor shows it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pos {
    pub line: u32,
    pub column: u32,
    pub offset: u32,
}

impl Pos {
    pub fn new(line: u32, column: u32, offset: u32) -> Self {
        Pos {
            line,
            column,
            offset,
        }
    }
}

/// A half-open range of source, from `start` up to but not including `end`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Span {
    pub start: Pos,
    pub end: Pos,
}

impl Span {
    pub fn new(start: Pos, end: Pos) -> Self {
        Span { start, end }
    }
}

/// What a token is.
///
/// Keywords are their own variants rather than a string: the parser matches on
/// them, and a keyword that is only a string is a keyword the parser can miss.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    // Literals and names.
    Ident,
    Int,
    Float,
    Char,
    Str,

    // Types the language starts with. HolyC spells its integers by size.
    KwI0,
    KwI8,
    KwI16,
    KwI32,
    KwI64,
    KwU0,
    KwU8,
    KwU16,
    KwU32,
    KwU64,
    KwF64,
    KwF32,
    KwBool,

    // Declarations and control flow, as in HolyC.
    KwClass,
    KwUnion,
    KwEnum,
    KwPublic,
    KwExtern,
    KwAsm,
    KwIf,
    KwElse,
    KwFor,
    KwWhile,
    KwDo,
    KwSwitch,
    KwCase,
    KwDefault,
    KwBreak,
    KwContinue,
    KwReturn,
    KwGoto,
    KwTry,
    KwCatch,
    KwThrow,
    KwSizeof,

    // Added by HolyC++.
    KwMatch,
    KwLet,
    KwMut,
    KwIn,
    KwTypedef,
    KwStatic,
    KwConst,
    KwTrue,
    KwFalse,
    KwNull,
    KwImport,
    KwUnsafe,
    KwWhere,
    KwRequires,
    KwEnsures,

    // Punctuation and operators.
    LParen,
    RParen,
    LBrace,
    RBrace,
    LBracket,
    RBracket,
    Comma,
    Semicolon,
    Colon,
    ColonColon,
    Dot,
    DotDot,
    DotDotEq,
    Arrow,
    FatArrow,
    Question,
    QuestionQuestion,
    At,
    Hash,

    Assign,
    PlusEq,
    MinusEq,
    StarEq,
    SlashEq,
    PercentEq,
    AmpEq,
    PipeEq,
    CaretEq,
    ShlEq,
    ShrEq,
    PlusPlus,
    MinusMinus,

    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Amp,
    Pipe,
    Caret,
    Tilde,
    Bang,
    Shl,
    Shr,
    AmpAmp,
    PipePipe,
    EqEq,
    BangEq,
    Lt,
    Le,
    Gt,
    Ge,
    /// HolyC's power operator, a backtick: `2`3` is 8.
    Power,

    /// A `$...$` DolDoc command inside a string, kept so the document layer can
    /// read it rather than losing it at the lexer.
    DolDoc,

    /// End of file. The parser can match on it instead of unwrapping an Option.
    Eof,
}

/// One token: what it is, the exact source text, and where it sits.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Token {
    pub kind: Kind,
    pub text: String,
    pub span: Span,
}

impl Token {
    pub fn new(kind: Kind, text: impl Into<String>, span: Span) -> Self {
        Token {
            kind,
            text: text.into(),
            span,
        }
    }
}

/// The keyword table. Identifiers are looked up here once, at lex time, so the
/// parser never compares strings.
///
/// `match`, `throw` and `const` are deliberately absent. TempleOS uses both as ordinary
/// names (`I64 match=1`, `U0 throw(I64 ch)`, `s.const=10000`), so HolyC++ takes them
/// as contextual
/// keywords: a name until the parser is in a position where only the construct can
/// appear. Reserving them cost real files for no gain, and old code that uses them
/// keeps compiling, which is the rule this project set for itself.
pub fn keyword(text: &str) -> Option<Kind> {
    Some(match text {
        "I0" => Kind::KwI0,
        "I8" => Kind::KwI8,
        "I16" => Kind::KwI16,
        "I32" => Kind::KwI32,
        "I64" => Kind::KwI64,
        "U0" => Kind::KwU0,
        "U8" => Kind::KwU8,
        "U16" => Kind::KwU16,
        "U32" => Kind::KwU32,
        "U64" => Kind::KwU64,
        "F64" => Kind::KwF64,
        "F32" => Kind::KwF32,
        "Bool" => Kind::KwBool,
        "class" => Kind::KwClass,
        "union" => Kind::KwUnion,
        "enum" => Kind::KwEnum,
        "public" => Kind::KwPublic,
        "extern" => Kind::KwExtern,
        "asm" => Kind::KwAsm,
        "if" => Kind::KwIf,
        "else" => Kind::KwElse,
        "for" => Kind::KwFor,
        "while" => Kind::KwWhile,
        "do" => Kind::KwDo,
        "switch" => Kind::KwSwitch,
        "case" => Kind::KwCase,
        "default" => Kind::KwDefault,
        "break" => Kind::KwBreak,
        "continue" => Kind::KwContinue,
        "return" => Kind::KwReturn,
        "goto" => Kind::KwGoto,
        "try" => Kind::KwTry,
        "catch" => Kind::KwCatch,
        "sizeof" => Kind::KwSizeof,
        "mut" => Kind::KwMut,
        "in" => Kind::KwIn,
        "typedef" => Kind::KwTypedef,
        "static" => Kind::KwStatic,
        "TRUE" | "true" => Kind::KwTrue,
        "FALSE" | "false" => Kind::KwFalse,
        "NULL" | "null" => Kind::KwNull,
        "import" => Kind::KwImport,
        "unsafe" => Kind::KwUnsafe,
        "where" => Kind::KwWhere,
        "requires" => Kind::KwRequires,
        "ensures" => Kind::KwEnsures,
        _ => return None,
    })
}

/// A one-word assembly instruction HolyC lets you write as a statement, mapped to
/// the 64-bit spelling this backend emits. `PUSHFD`/`POPFD` are 32-bit mnemonics;
/// in 64-bit code they mean `pushfq`/`popfq`.
pub fn bare_instruction(name: &str) -> Option<&'static str> {
    Some(match name {
        "PUSHFD" => "pushfq",
        "POPFD" => "popfq",
        "PUSHF" => "pushfq",
        "POPF" => "popfq",
        "CLI" => "cli",
        "STI" => "sti",
        "HLT" => "hlt",
        "NOP" => "nop",
        "CLD" => "cld",
        "STD" => "std",
        "PAUSE" => "pause",
        "CPUID" => "cpuid",
        "RDTSC" => "rdtsc",
        "LFENCE" => "lfence",
        "MFENCE" => "mfence",
        "SFENCE" => "sfence",
        "UD2" => "ud2",
        "IRET" | "IRETD" => "iretq",
        // `Kernel/MultiProc.HC` writes `WBINVD` alone on a line, with a comment after
        // it and no semicolon, and then a `*(...)` statement on the next line. Without
        // this the name was read as a value and the `*` of the next statement as
        // multiplication, which refused the file.
        "WBINVD" => "wbinvd",
        "INVD" => "invd",
        "SWAPGS" => "swapgs",
        "RDTSCP" => "rdtscp",
        "CLTS" => "clts",
        _ => return None,
    })
}
