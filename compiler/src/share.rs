//! Which `#define` bodies are constants the whole tree may share.
//!
//! HolyC has no `#include`: a file uses names another file defined, and the compiler
//! has to decide which macros mean the same thing everywhere. The rules here are the
//! ones that survived the corpus, and each one has a test because getting them wrong
//! is either a refusal or, worse, a wrong value pasted into code.

use crate::token;

/// A macro whose body is a compile-time block: `#define __DATE__ #exe{...}`.
///
/// It is not a constant, but it is shareable all the same, and for the reason
/// TempleOS has one namespace: the body runs where the name is *used*, which is what
/// makes `__LINE__` and `__FILE__` mean the use site rather than the header. So a
/// header's `#exe` macro reaches a file that does not include it, exactly like a
/// header's constant does.
/// The predefined macros a `#exe` body is shared for. `__DATE__` and `__TIME__` do
/// not depend on the use site at all; `__FILE__` and `__LINE__` do, and the body
/// answers from the compile-time context (`Fs->last_cc->lex_include_stk->full_name`
/// and `->line_num`), so a shared body still means the place the name was used.
/// `__CMD_LINE__` reads the compiler's flags, which this compiler does not carry,
/// and `__DIR__` is already answered when the file is lexed.
pub fn is_compile_time_body(name: &str, body: &[token::Token]) -> bool {
    matches!(name, "__DATE__" | "__TIME__" | "__FILE__" | "__LINE__")
        && body.first().map(|t| t.kind) == Some(token::Kind::Hash)
        && body.get(1).map(|t| t.text.as_str()) == Some("exe")
}

pub fn is_constant_body(
    body: &[token::Token],
    shared: &std::collections::HashMap<String, Vec<token::Token>>,
    classes: &std::collections::HashSet<String>,
) -> bool {
    if body.iter().all(is_literal_token) {
        return true;
    }
    // `#define DOC_DFT I32_MIN` is an alias: the body is one name that is already
    // a constant for the tree.
    if body.len() == 1 && shared.contains_key(&body[0].text) {
        return true;
    }

    // `#define FILEMASK_TXT FILEMASK_DD ";*.TXT*"` builds text out of another text
    // constant and a literal. HolyC joins a run of string literals, so the value is
    // a string, and pasting it where a string belongs is exactly right.
    if body.len() >= 2 && body.iter().all(|t| is_text_token(t, shared, 0)) {
        return true;
    }
    // `#define DOC_ATTR_DFT_TEXT WHITE<<4+BLACK` is a constant expression that was
    // never wrapped in parentheses. Every name in it is a shared constant and every
    // other token is an operator or a number, so its value is a number too.
    if body.iter().all(|t| {
        is_literal_token(t)
            || shared.contains_key(&t.text)
            || matches!(
                t.text.as_str(),
                "(" | ")" | "+" | "-" | "*" | "/" | "%" | "<<" | ">>" | "&" | "|" | "^" | "~" | "!"
            )
    }) {
        return true;
    }
    // `#define FAT32_ENTRIES_BITS Bsf(FAT32_ENTRIES_PER_BLK)` is a call, but not to
    // anything that runs: the bit scans are folded by the compiler itself, so a body
    // made of one of them and a constant argument has a value, not an effect.
    if let Some(kept) = intrinsic_call(body, shared, classes) {
        if kept {
            return true;
        }
    }
    let parenthesised = body.first().map(|t| t.kind) == Some(token::Kind::LParen)
        && body.last().map(|t| t.kind) == Some(token::Kind::RParen);
    if !parenthesised {
        return false;
    }
    // `#define CDIR_SIZE (sizeof(CDirEntry)-offset(CDirEntry.start))` is a
    // compile-time expression: the backend evaluates sizeof and offset of a
    // laid-out class itself. A body that asks for a size or an offset therefore has
    // no run-time name in it, whatever names it mentions, so those names are
    // allowed where a plain body would not be.
    let compile_time = body.iter().any(|t| {
        t.kind == token::Kind::KwSizeof || (t.kind == token::Kind::Ident && t.text == "offset")
    });
    body.iter().all(|t| {
        is_literal_token(t)
            || shared.contains_key(&t.text)
            || classes.contains(&t.text)
            || (compile_time
                && matches!(
                    t.kind,
                    token::Kind::KwSizeof
                        | token::Kind::Ident
                        | token::Kind::Dot
                        | token::Kind::Arrow
                ))
            || t.text == "sizeof"
            || t.text == "offset"
            // A builtin type name is allowed because HolyC writes a bit pattern as
            // a cast: `#define π (0x400921FB54442D18(F64))` is the double nearest to
            // pi, spelled as its bits. That body has no free name in it.
            || is_builtin_type_token(t)
            || matches!(
                t.text.as_str(),
                "(" | ")" | "+" | "-" | "*" | "/" | "%" | "<<" | ">>" | "&" | "|" | "^" | "~" | "!"
                    // `offset(CDirEntry.start)` reaches a field with a dot.
                    | "."
            )
    })
}

/// Whether the body is one call to an intrinsic the compiler folds, with a constant
/// argument. `Some(true)` means yes, `Some(false)` means it is a call to an intrinsic
/// but something inside it is not a constant, and `None` means it is not one of these
/// calls at all.
fn intrinsic_call(
    body: &[token::Token],
    shared: &std::collections::HashMap<String, Vec<token::Token>>,
    classes: &std::collections::HashSet<String>,
) -> Option<bool> {
    let name = body.first()?;
    if name.kind != token::Kind::Ident || !is_folded_intrinsic(&name.text) {
        return None;
    }
    if body.get(1).map(|t| t.kind) != Some(token::Kind::LParen) {
        return None;
    }
    if body.last().map(|t| t.kind) != Some(token::Kind::RParen) {
        return None;
    }
    let inner = &body[2..body.len() - 1];
    Some(inner.iter().all(|t| {
        is_literal_token(t)
            || shared.contains_key(&t.text)
            || classes.contains(&t.text)
            || t.kind == token::Kind::KwSizeof
            || t.text == "sizeof"
            || is_builtin_type_token(t)
            || matches!(
                t.text.as_str(),
                "(" | ")" | "+" | "-" | "*" | "/" | "%" | "<<" | ">>" | "&" | "|" | "^" | "~" | "!"
                    | "." | "->"
            )
    }))
}

/// The calls the compiler evaluates itself instead of emitting a call for.
fn is_folded_intrinsic(name: &str) -> bool {
    matches!(name, "Bsf" | "Bsr")
}

/// Whether a token is text, or a constant whose body is only text.
fn is_text_token(
    token: &token::Token,
    shared: &std::collections::HashMap<String, Vec<token::Token>>,
    depth: usize,
) -> bool {
    if token.kind == token::Kind::Str {
        return true;
    }
    if token.kind != token::Kind::Ident || depth > 4 {
        return false;
    }
    match shared.get(&token.text) {
        Some(body) if !body.is_empty() => body.iter().all(|t| is_text_token(t, shared, depth + 1)),
        _ => false,
    }
}

/// Whether a token is one of the types the language starts with.
fn is_builtin_type_token(token: &token::Token) -> bool {
    matches!(
        token.kind,
        token::Kind::KwI0
            | token::Kind::KwI8
            | token::Kind::KwI16
            | token::Kind::KwI32
            | token::Kind::KwI64
            | token::Kind::KwU0
            | token::Kind::KwU8
            | token::Kind::KwU16
            | token::Kind::KwU32
            | token::Kind::KwU64
            | token::Kind::KwF32
            | token::Kind::KwF64
            | token::Kind::KwBool
    )
}

/// A token a constant can be made of: a number, a character or a string, or the
/// sign in front of a number. Anything else is code, and code stays in its file.
fn is_literal_token(token: &token::Token) -> bool {
    matches!(
        token.kind,
        token::Kind::Int | token::Kind::Float | token::Kind::Char | token::Kind::Str
    ) || token.text == "-"
        || token.text == "+"
}
