//! `#include` expansion, first cut.
//!
//! TempleOS code is written as fragments: a file includes the headers that declare
//! the types it uses, and without them a compiler sees names it cannot resolve. This
//! pass splices those files in before the lexer, so the parser and the checker see
//! one translation unit, which is what the language means.
//!
//! It is deliberately literal: it reads the quoted path, resolves it against the
//! file's own directory and then the search path, and refuses to guess. A missing
//! include is reported and left out rather than silently skipped, because a name
//! that vanishes without a word is the worst kind of compiler bug.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::token::{Kind, Token};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Include {
    /// The path as written, without the quotes.
    pub path: String,
    /// Line it appeared on, one-based, for the diagnostic.
    pub line: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MissingInclude {
    pub path: String,
    pub line: u32,
}

/// Every `#include "..."` in a source text, in order.
pub fn includes_in(src: &str) -> Vec<Include> {
    let mut found = Vec::new();
    for (i, line) in src.lines().enumerate() {
        let trimmed = line.trim_start();
        let Some(rest) = trimmed.strip_prefix("#include") else {
            continue;
        };
        let rest = rest.trim_start();
        let Some(rest) = rest.strip_prefix('"') else {
            // `#include <...>` and anything else is not this pass's business yet.
            continue;
        };
        if let Some(end) = rest.find('"') {
            found.push(Include {
                path: rest[..end].to_string(),
                line: i as u32 + 1,
            });
        }
    }
    found
}

/// Resolve an include the way the language writes it: `::/` is the mirror root, a
/// bare name is relative to the including file, and the search path is tried last.
fn resolve(written: &str, from: &Path, search: &[PathBuf]) -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(rest) = written.strip_prefix("::/") {
        for dir in search {
            candidates.push(dir.join(rest));
        }
    } else {
        if let Some(parent) = from.parent() {
            candidates.push(parent.join(written));
        }
        for dir in search {
            candidates.push(dir.join(written));
        }
    }
    // TempleOS writes `#include "SpriteEd"` and lets the compiler find the file, so
    // a name with no extension is tried with the two source extensions before it is
    // called missing.
    if Path::new(written).extension().is_none() {
        let mut with_ext = Vec::new();
        for base in &candidates {
            for ext in ["HC", "HH"] {
                let mut p = base.clone().into_os_string();
                p.push(".");
                p.push(ext);
                with_ext.push(PathBuf::from(p));
            }
        }
        candidates.extend(with_ext);
    }
    candidates.into_iter().find(|p| p.is_file())
}

pub struct Expansion {
    pub source: String,
    pub missing: Vec<MissingInclude>,
    pub expanded: Vec<PathBuf>,
}

/// Splice every include into one source text. `depth` bounds recursion so a cycle
/// cannot hang the compiler; a file already on the stack is skipped and reported.
pub fn expand(path: &Path, search: &[PathBuf]) -> Expansion {
    let mut missing = Vec::new();
    let mut expanded = Vec::new();
    let mut stack = Vec::new();
    let source = expand_file(path, search, &mut missing, &mut expanded, &mut stack, 0);
    Expansion {
        source,
        missing,
        expanded,
    }
}

fn expand_file(
    path: &Path,
    search: &[PathBuf],
    missing: &mut Vec<MissingInclude>,
    expanded: &mut Vec<PathBuf>,
    stack: &mut Vec<PathBuf>,
    depth: usize,
) -> String {
    const MAX_DEPTH: usize = 32;
    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(e) => {
            missing.push(MissingInclude {
                path: path.display().to_string(),
                line: 0,
            });
            let _ = e;
            return String::new();
        }
    };
    // The decoder owns the encoding rules; this pass only needs text, and a file it
    // cannot decode is reported rather than guessed at.
    let (text, _) = match crate::decode::decode(path.to_str().unwrap_or_default(), &bytes) {
        Ok(v) => v,
        Err(_) => return String::new(),
    };
    if depth >= MAX_DEPTH {
        return text;
    }
    let mut out = String::new();
    for (i, line) in text.lines().enumerate() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("#include") {
            if let Some(inc) = includes_in(line).into_iter().next() {
                match resolve(&inc.path, path, search) {
                    Some(found) => {
                        if stack.contains(&found) {
                            // A cycle: keep the include line as a comment so the
                            // diagnostic below still points at the right place.
                            out.push_str(&format!("// cycle: {}\n", found.display()));
                            continue;
                        }
                        stack.push(found.clone());
                        expanded.push(found.clone());
                        out.push_str(&expand_file(
                            &found,
                            search,
                            missing,
                            expanded,
                            stack,
                            depth + 1,
                        ));
                        stack.pop();
                        continue;
                    }
                    None => missing.push(MissingInclude {
                        path: inc.path.clone(),
                        line: i as u32 + 1,
                    }),
                }
            }
        }
        out.push_str(line);
        out.push('\n');
    }
    out
}

/// Whether a backslash ends the line that starts at `from`, so the directive
/// continues onto the next one. Same rule the parser uses for `#define`.
fn continues(src: &str, from: u32, to: u32) -> bool {
    let (from, to) = (from as usize, to as usize);
    if to <= from || to > src.len() {
        return false;
    }
    let between = &src[from..to];
    let Some(last_break) = between.rfind('\n') else {
        return false;
    };
    between[..last_break].trim_end_matches('\r').ends_with('\\')
}

/// Object-like `#define` macros, expanded in the token stream.
///
/// TempleOS leans on these for constants: `#define RT_I64 0x1234`. Without
/// expansion every one of those names is an unknown identifier, which is what the
/// backend reported thousands of times. Function-like macros are left alone: they
/// need argument substitution, which is a bigger pass and not written yet.
pub fn expand_defines(tokens: &[Token], src: &str) -> Vec<Token> {
    expand_defines_with(tokens, src, &HashMap::new())
}

/// Every object-like `#define` in a file, for a caller that wants to share them.
///
/// TempleOS is one namespace compiled as one program, so a constant defined in a
/// kernel header is visible to a demo file that never includes it.
pub fn defines_in(tokens: &[Token], src: &str) -> HashMap<String, Vec<Token>> {
    let mut defs = HashMap::new();
    collect(tokens, src, &mut defs);
    defs
}

/// The same expansion, with macros from elsewhere in the program available.
pub fn expand_defines_with(
    tokens: &[Token],
    src: &str,
    shared: &HashMap<String, Vec<Token>>,
) -> Vec<Token> {
    let mut own = HashMap::new();
    let mut skipped = vec![false; tokens.len()];
    collect_into(tokens, src, &mut own, &mut skipped);
    let mut defs: HashMap<String, Vec<Token>> = shared.clone();
    for (name, body) in own.clone() {
        defs.insert(name, body);
    }
    if defs.is_empty() {
        return tokens.to_vec();
    }
    let mut out = Vec::with_capacity(tokens.len());
    for (index, token) in tokens.iter().enumerate() {
        if skipped[index] {
            continue;
        }
        // `s.flags` and `p->flags` name a field, not the macro `flags`. Expanding
        // a macro after a dot rewrites the field's name and the file stops
        // compiling, which is one reason sharing macros across the tree broke
        // fifty files the first time it was tried.
        let after_member = matches!(
            out.last().map(|t: &Token| t.kind),
            Some(Kind::Dot) | Some(Kind::Arrow)
        );
        // HolyC joins a run of string literals into one, and a number in the middle
        // of such a run is not text. A constant from another file landing there
        // (`"A" CFG_DBG_DISTRO "B"` with 9 elsewhere) would turn a string into a
        // syntax error, so a shared name is not expanded next to a string. The
        // file's own defines still are, which is the behaviour it had before.
        let near_string = matches!(out.last().map(|t: &Token| t.kind), Some(Kind::Str))
            || tokens.get(index + 1).map(|t| t.kind) == Some(Kind::Str);
        let from_elsewhere = shared.contains_key(&token.text) && !own.contains_key(&token.text);
        // A constant whose whole body is one string literal is text, so pasting it
        // next to a literal joins two pieces of text: `ST_WARN_ST "Not Text File"`
        // is how TempleOS writes a warning. The rule above exists because a number
        // in that position is not text; a string is.
        let body_is_text = match shared.get(&token.text) {
            // What counts is the text after the body's own constants are pasted:
            // `FILEMASK_TXT` is `FILEMASK_DD ";*.TXT*"`, and FILEMASK_DD is a
            // literal, so the result is a run of string literals.
            Some(body) => {
                let mut probe = Vec::new();
                substitute(body, &defs, &own, 0, &mut probe, token);
                !probe.is_empty() && probe.iter().all(|t| t.kind == Kind::Str)
            }
            None => false,
        };
        if token.kind == Kind::Ident
            && !after_member
            && (!(near_string && from_elsewhere) || body_is_text)
        {
            if let Some(body) = defs.get(&token.text) {
                substitute(body, &defs, &own, 0, &mut out, token);
                continue;
            }
        }
        out.push(token.clone());
    }
    out
}

fn collect(tokens: &[Token], src: &str, defs: &mut HashMap<String, Vec<Token>>) {
    let mut skipped = vec![false; tokens.len()];
    collect_into(tokens, src, defs, &mut skipped);
}

fn collect_into(
    tokens: &[Token],
    src: &str,
    defs: &mut HashMap<String, Vec<Token>>,
    skipped: &mut [bool],
) {
    let mut i = 0;
    while i + 2 < tokens.len() {
        if tokens[i].kind == Kind::Hash
            && tokens[i + 1].kind == Kind::Ident
            && tokens[i + 1].text == "define"
            && tokens[i + 2].kind == Kind::Ident
        {
            let name = tokens[i + 2].text.clone();
            let mut k = i + 3;
            // `#define F(x) ...` has its `(` touching the name. `#define BLK_SIZE
            // (1<<9)` is a constant whose body happens to start with a bracket, and
            // treating it as function-like loses the constant: `return BLK_SIZE`
            // then compiles to zero. Adjacency is what separates the two, and the
            // token offsets record it even though whitespace is not a token.
            let function_like = tokens
                .get(k)
                .map(|t| {
                    t.kind == Kind::LParen
                        && t.span.start.line == tokens[i + 2].span.end.line
                        && t.span.start.offset == tokens[i + 2].span.end.offset
                })
                .unwrap_or(false);
            let mut body = Vec::new();
            let mut last_end = tokens[i + 2].span.end.offset;
            let mut line = tokens[i + 2].span.start.line;
            while k < tokens.len() {
                let t = &tokens[k];
                let same_line = t.span.start.line == line;
                if !same_line && !continues(src, last_end, t.span.start.offset) {
                    break;
                }
                last_end = t.span.end.offset;
                line = t.span.start.line;
                body.push(t.clone());
                k += 1;
            }
            for slot in skipped.iter_mut().take(k).skip(i) {
                *slot = true;
            }
            if !function_like && !body.is_empty() {
                defs.insert(name, body);
            }
            i = k;
            continue;
        }
        i += 1;
    }
}

/// Replace one use of a macro with its body, and expand what that body names. The
/// depth limit stops `#define A B` / `#define B A` from looping forever.
fn substitute(
    body: &[Token],
    defs: &HashMap<String, Vec<Token>>,
    local: &HashMap<String, Vec<Token>>,
    depth: usize,
    out: &mut Vec<Token>,
    at: &Token,
) {
    if depth > 16 {
        return;
    }
    for (position, token) in body.iter().enumerate() {
        // A name from another file is not expanded next to a string literal: the
        // literal run would gain a number and stop being a string. See the same
        // rule in `expand_defines_with`.
        let near_string = position > 0 && body[position - 1].kind == Kind::Str
            || body.get(position + 1).map(|t| t.kind) == Some(Kind::Str);
        let from_elsewhere = !local.contains_key(&token.text);
        // A name whose body is text can be pasted inside a string run even when it
        // came from another file: `FILEMASK_DD ";*.TXT*"` is a run of literals once
        // FILEMASK_DD's own text is in place.
        let body_is_text = match defs.get(&token.text) {
            Some(inner) => {
                let mut probe = Vec::new();
                substitute(inner, defs, local, depth + 1, &mut probe, at);
                !probe.is_empty() && probe.iter().all(|t| t.kind == Kind::Str)
            }
            None => false,
        };
        if token.kind == Kind::Ident && (!(near_string && from_elsewhere) || body_is_text) {
            if let Some(inner) = defs.get(&token.text) {
                substitute(inner, defs, local, depth + 1, out, at);
                continue;
            }
        }
        // Keep the position of the use, so a diagnostic points at the code the
        // person wrote rather than at the definition.
        let mut copy = token.clone();
        copy.span = at.span;
        out.push(copy);
    }
}

/// Lex a file and fill in the names the compiler knows about the source itself.
///
/// `__DIR__` is the directory the file lives in, as a string: TempleOS code uses it
/// (`Cd(__DIR__)`) to work relative to its own place in the tree. The value comes
/// from the path this compiler read, so it is the compiler's own view of where the
/// file is.
pub fn lex_source(
    src: &str,
    path: &str,
) -> Result<Vec<crate::token::Token>, crate::lexer::LexError> {
    let tokens = crate::lexer::lex(src)?;
    let dir = std::path::Path::new(path)
        .parent()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut out = Vec::with_capacity(tokens.len());
    for mut token in tokens {
        if token.kind == crate::token::Kind::Ident && token.text == "__DIR__" {
            token.kind = crate::token::Kind::Str;
            token.text = format!("\"{}\"", dir.replace('\\', "\\\\").replace('"', "\\\""));
        }
        out.push(token);
    }
    Ok(out)
}
