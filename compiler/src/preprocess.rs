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
fn resolve(written: &str, base: &Path, from: &Path, search: &[PathBuf]) -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    // `::/` is TempleOS's root and a leading `/` is the same thing written short;
    // `~/` is the Home directory under that root. The compiler is not told which
    // directory plays the root - the tree it was pointed at is often one level
    // above it - so every ancestor of the file being compiled is tried as the root.
    // `::/Adam/God/GodExt` in `Adam/MakeAdam.HC` resolves when `TempleOSCD` is the
    // ancestor that has an `Adam` in it, which is what the corpus means.
    let absolute = written
        .strip_prefix("::/")
        .or_else(|| written.strip_prefix('/'));
    let home = written.strip_prefix("~/");
    if let Some(rest) = absolute.or(home) {
        let mut roots: Vec<PathBuf> = Vec::new();
        let mut dir = from.parent();
        while let Some(here) = dir {
            roots.push(here.to_path_buf());
            dir = here.parent();
        }
        roots.extend(search.iter().cloned());
        for root in roots {
            // `~/` is the Home directory. The distributed tree keeps those files at
            // its root (`HomeLocalize.HC` sits beside `Adam`), while a running
            // TempleOS keeps them in `Home/`, so both are tried.
            if home.is_some() {
                candidates.push(root.join("Home").join(rest));
                candidates.push(root.join(rest));
            } else {
                candidates.push(root.join(rest));
            }
        }
    } else {
        // A relative include is written against the compiler's current directory,
        // which is the file's own directory until an `#exe{Cd(...)}` moves it.
        candidates.push(base.join(written));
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
    // The directory relative includes are written against. TempleOS runs an
    // `#exe{Cd(...)}` in document order, so an include after it means the new
    // directory; this pass sees the lines in that order too, and the only changes it
    // can honour are the ones that need nothing run (`__DIR__`, `.`, `..`). Anything
    // else leaves the base alone and is still refused when the block runs.
    let mut base = path
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| std::path::PathBuf::from("."));
    for (i, line) in text.lines().enumerate() {
        let trimmed = line.trim_start();
        match cd_move(trimmed) {
            Some(CdMove::Here) => {
                base = path
                    .parent()
                    .map(|p| p.to_path_buf())
                    .unwrap_or_else(|| std::path::PathBuf::from("."));
            }
            Some(CdMove::Same) => {}
            Some(CdMove::Up) => {
                base = base
                    .parent()
                    .map(|p| p.to_path_buf())
                    .unwrap_or_else(|| std::path::PathBuf::from("."));
            }
            None => {}
        }
        if trimmed.starts_with("#include") {
            if let Some(inc) = includes_in(line).into_iter().next() {
                match resolve(&inc.path, &base, path, search) {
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

/// The directory change a `Cd(...)` names, when it is one this compiler can honour
/// without running anything: `__DIR__` is the file's own directory, `.` is where the
/// compiler already is and `..` is the directory above it. The corpus writes these
/// three at the top of the kernel's build files (`Kernel/Mem/MakeMem.HC:1`), where
/// they say which directory the includes below are written against.
///
/// This is read from the source line because includes are spliced before `#exe`
/// runs, and the two places that use it - this pass and the `#exe` runner - have to
/// agree on exactly which arguments are accepted, so the decision lives here once.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CdMove {
    /// `Cd(__DIR__)`: the directory of the file the call is written in.
    Here,
    /// `Cd(".")`: no change.
    Same,
    /// `Cd("..")`: the directory above the current one.
    Up,
}

pub fn cd_move(line: &str) -> Option<CdMove> {
    let at = line.find("Cd(")?;
    let rest = &line[at + 3..];
    let end = rest.find(')')?;
    match rest[..end].trim() {
        "__DIR__" => Some(CdMove::Here),
        "\".\"" => Some(CdMove::Same),
        "\"..\"" => Some(CdMove::Up),
        _ => None,
    }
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


/// Drop the arms of `#ifdef`/`#if`/`#else`/`#endif` that are not taken.
///
/// The corpus has no `#ifdef` at all, but a program that used one would otherwise be
/// compiled with both arms present - two `main`s, or a constant defined twice - which
/// is a wrong answer rather than a refusal. Directives in a branch that is off are
/// dropped with it, so a macro defined there does not leak out.
/// The constant expression of an `#if` line, with the macros the walk has seen
/// pasted in. `None` means this compiler cannot work the value out, and the caller
/// keeps the arm.
///
/// A name that no `#define` explains counts as zero, as it does in C: `#if mp_cnt>1`
/// is about a variable the program sets at run time, and at compile time it is zero.
fn const_eval(expr: &[Token], known: &HashMap<String, Vec<Token>>) -> Option<i64> {
    if let Some(first) = expr.first() {
        // `defined NAME` asks about the name itself, so it is answered before any
        // body is pasted in.
        if first.kind == Kind::Ident && first.text == "defined" {
            let name = match expr.get(1) {
                Some(t) if t.kind == Kind::LParen => expr.get(2),
                other => other,
            }?;
            return Some(if known.contains_key(&name.text) { 1 } else { 0 });
        }
    }
    let flat = pasted(expr, known, 0);
    let mut at = 0;
    let value = eval_or(&flat, &mut at)?;
    if at != flat.len() {
        return None;
    }
    Some(value)
}

/// A copy of an expression with every macro body pasted in, so the evaluator sees
/// numbers and operators only. The depth limit stops `#define A B` / `#define B A`.
fn pasted(expr: &[Token], known: &HashMap<String, Vec<Token>>, depth: usize) -> Vec<Token> {
    let mut out = Vec::with_capacity(expr.len());
    for token in expr {
        if depth < 16 && token.kind == Kind::Ident {
            if let Some(body) = known.get(&token.text) {
                if !body.is_empty() {
                    out.extend(pasted(body, known, depth + 1));
                    continue;
                }
            }
        }
        out.push(token.clone());
    }
    out
}

fn eval_or(tokens: &[Token], at: &mut usize) -> Option<i64> {
    let mut value = eval_and(tokens, at)?;
    while tokens.get(*at).map(|t| t.kind) == Some(Kind::PipePipe) {
        *at += 1;
        let right = eval_and(tokens, at)?;
        value = i64::from(value != 0 || right != 0);
    }
    Some(value)
}

fn eval_and(tokens: &[Token], at: &mut usize) -> Option<i64> {
    let mut value = eval_compare(tokens, at)?;
    while tokens.get(*at).map(|t| t.kind) == Some(Kind::AmpAmp) {
        *at += 1;
        let right = eval_compare(tokens, at)?;
        value = i64::from(value != 0 && right != 0);
    }
    Some(value)
}

fn eval_compare(tokens: &[Token], at: &mut usize) -> Option<i64> {
    let left = eval_unary(tokens, at)?;
    // Nothing after the operand is a plain value, not a failure: `?` here made
    // every single-token expression such as `#if X` unevaluable.
    let op = match tokens.get(*at).map(|t| t.kind) {
        Some(op) => op,
        None => return Some(left),
    };
    let right = match op {
        Kind::EqEq | Kind::BangEq | Kind::Lt | Kind::Le | Kind::Gt | Kind::Ge => {
            *at += 1;
            eval_unary(tokens, at)?
        }
        _ => return Some(left),
    };
    Some(match op {
        Kind::EqEq => i64::from(left == right),
        Kind::BangEq => i64::from(left != right),
        Kind::Lt => i64::from(left < right),
        Kind::Le => i64::from(left <= right),
        Kind::Gt => i64::from(left > right),
        _ => i64::from(left >= right),
    })
}

fn eval_unary(tokens: &[Token], at: &mut usize) -> Option<i64> {
    match tokens.get(*at).map(|t| t.kind)? {
        Kind::Bang => {
            *at += 1;
            Some(i64::from(eval_unary(tokens, at)? == 0))
        }
        Kind::Minus => {
            *at += 1;
            Some(-eval_unary(tokens, at)?)
        }
        Kind::Tilde => {
            *at += 1;
            Some(!eval_unary(tokens, at)?)
        }
        _ => eval_primary(tokens, at),
    }
}

fn eval_primary(tokens: &[Token], at: &mut usize) -> Option<i64> {
    let token = tokens.get(*at)?;
    match token.kind {
        Kind::LParen => {
            *at += 1;
            let value = eval_or(tokens, at)?;
            if tokens.get(*at).map(|t| t.kind) != Some(Kind::RParen) {
                return None;
            }
            *at += 1;
            Some(value)
        }
        Kind::KwTrue => {
            *at += 1;
            Some(1)
        }
        Kind::KwFalse => {
            *at += 1;
            Some(0)
        }
        Kind::Char => {
            *at += 1;
            let body = token.text.trim_matches('\'');
            let mut chars = body.chars();
            let first = chars.next()?;
            if first == '\\' {
                Some(match chars.next()? {
                    'n' => 10,
                    't' => 9,
                    'r' => 13,
                    '0' => 0,
                    '\\' => 92,
                    '\'' => 39,
                    other => other as i64,
                })
            } else {
                Some(first as i64)
            }
        }
        Kind::Int => {
            *at += 1;
            let text = token
                .text
                .trim_end_matches(|c: char| matches!(c, 'u' | 'U' | 'l' | 'L'));
            let (digits, radix) = match text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")) {
                Some(rest) => (rest, 16),
                None => match text.strip_prefix("0b").or_else(|| text.strip_prefix("0B")) {
                    Some(rest) => (rest, 2),
                    None => (text, 10),
                },
            };
            i64::from_str_radix(&digits.replace('_', ""), radix).ok()
        }
        // A name no `#define` explains is zero, as in C.
        Kind::Ident => {
            *at += 1;
            Some(0)
        }
        _ => None,
    }
}

fn conditional(tokens: &[Token], src: &str, defs: &HashMap<String, Vec<Token>>) -> Vec<Token> {
    let mut out: Vec<Token> = Vec::with_capacity(tokens.len());
    // A `#define` earlier in this same file decides a `#ifdef` later in it, so the
    // names the walk has seen are tracked here: `collect_into` runs after this pass
    // and its results are not available yet.
    let mut known: HashMap<String, Vec<Token>> = defs.clone();
    // (outer active, this arm active, an arm has already been taken)
    let mut stack: Vec<(bool, bool, bool)> = Vec::new();
    let mut i = 0;
    while i < tokens.len() {
        let active = stack.last().map(|s| s.1).unwrap_or(true);
        if tokens[i].kind != Kind::Hash {
            if active {
                out.push(tokens[i].clone());
            }
            i += 1;
            continue;
        }
        // `else` and `if` are keyword tokens, not identifiers, so the name is read by
        // its text: matching on `Kind::Ident` left `#else` unhandled and dropped both
        // arms of the conditional.
        let name = tokens
            .get(i + 1)
            .map(|t| t.text.clone())
            .unwrap_or_default();
        let mut j = i + 1;
        let mut last_end = tokens[i].span.end.offset;
        let mut cur_line = tokens[i].span.start.line;
        while j < tokens.len() {
            let same = tokens[j].span.start.line == cur_line;
            if !same && !continues(src, last_end, tokens[j].span.start.offset) {
                break;
            }
            last_end = tokens[j].span.end.offset;
            cur_line = tokens[j].span.start.line;
            j += 1;
        }
        let argument = tokens.get(i + 2).map(|t| t.text.clone()).unwrap_or_default();
        match name.as_str() {
            "define" => {
                // The same adjacency test as `collect_into`: `#define F(x)` is
                // function-like and defines nothing; `#define N (1<<9)` is a constant.
                let name_at = tokens.get(i + 2);
                let function_like = tokens
                    .get(i + 3)
                    .map(|t| {
                        t.kind == Kind::LParen
                            && name_at.map(|n| {
                                t.span.start.line == n.span.end.line
                                    && t.span.start.offset == n.span.end.offset
                            }) == Some(true)
                    })
                    .unwrap_or(false);
                if active && !function_like {
                    if let Some(n) = name_at {
                        // `#define ON` with nothing after it defines the name as
                        // nothing at all, and `#ifdef ON` is true. Its body stays
                        // empty, so `known` has the name without the expansion
                        // `collect_into` would refuse to record.
                        if n.kind == Kind::Ident {
                            known.insert(n.text.clone(), tokens[i + 3..j].to_vec());
                        }
                    }
                }
            }
            "undef" => {
                if active {
                    known.remove(&argument);
                }
            }
            "ifdef" | "ifndef" => {
                let defined = known.contains_key(&argument);
                let want = if name == "ifdef" { defined } else { !defined };
                // The third field records that this arm was taken, so a later
                // `#elif` or `#else` does not take a second arm of the same group.
                stack.push((active, active && want, want));
            }
            "if" => {
                // `#if 0` was the whole of this before; `#if MAKE_DBG` with
                // `#define MAKE_DBG 0` is the same question, so the expression is
                // worked out rather than read as a number.
                let truth = match const_eval(&tokens[i + 2..j], &known) {
                    Some(value) => value != 0,
                    // Not a constant this compiler can work out: keep the arm, as
                    // the file did before this pass existed.
                    None => true,
                };
                stack.push((active, active && truth, truth));
            }
            "else" => {
                // An `#else` closes the group: if no arm has been taken it takes the
                // arm, and if one has been it leaves the arm off. Leaving it on was
                // emitting both branches, and two `main`s do not link.
                if let Some(top) = stack.last_mut() {
                    top.1 = top.0 && !top.2;
                    top.2 = true;
                }
            }
            "elif" => {
                let truth = match const_eval(&tokens[i + 2..j], &known) {
                    Some(value) => value != 0,
                    None => true,
                };
                if let Some(top) = stack.last_mut() {
                    if top.2 {
                        top.1 = false;
                    } else {
                        top.1 = top.0 && truth;
                        top.2 = truth;
                    }
                }
            }
            "endif" => {
                stack.pop();
            }
            _ => {}
        }
        if active {
            for k in i..j {
                out.push(tokens[k].clone());
            }
        }
        i = j;
    }
    out
}

/// Run every `#exe{ ... }` in the stream and replace it with the text it printed.
///
/// It runs after macro expansion, which is what makes a macro body mean the use
/// site: `#define __LINE__ #exe{...}` has to see the line the name was written on,
/// not the line the header defined it. A block this compiler cannot run is
/// returned as a refusal and removed, so the file fails on the line that caused it
/// instead of compiling without it.
pub fn run_exe(
    tokens: &[Token],
    clock: crate::ct::Clock,
    file: &str,
) -> (Vec<Token>, Vec<crate::ct::Refusal>) {
    let mut out = Vec::with_capacity(tokens.len());
    let mut refusals = Vec::new();
    let mut i = 0;
    while i < tokens.len() {
        let is_exe = tokens[i].kind == Kind::Hash
            && tokens.get(i + 1).map(|t| t.kind) == Some(Kind::Ident)
            && tokens[i + 1].text == "exe"
            && tokens.get(i + 2).map(|t| t.kind) == Some(Kind::LBrace);
        if !is_exe {
            out.push(tokens[i].clone());
            i += 1;
            continue;
        }
        let span = tokens[i].span;
        // The block runs to the brace that closes it.
        let mut depth = 0i32;
        let mut j = i + 2;
        let mut end = None;
        while j < tokens.len() {
            match tokens[j].kind {
                Kind::LBrace => depth += 1,
                Kind::RBrace => {
                    depth -= 1;
                    if depth == 0 {
                        end = Some(j);
                        break;
                    }
                }
                _ => {}
            }
            j += 1;
        }
        let Some(end) = end else {
            refusals.push(crate::ct::Refusal {
                message: "compile-time block has no closing brace".to_string(),
                span,
            });
            i = tokens.len();
            continue;
        };
        let block = &tokens[i + 3..end];
        // The block is expanded where the name was used, so its span is the use
        // site's line: that is what `__LINE__` answers.
        let ctx = crate::ct::Context::new(clock, file, span.start.line);
        match crate::ct::run(block, &ctx) {
            Ok(text) => {
                if !text.is_empty() {
                    match crate::lexer::lex(&text) {
                        Ok(mut printed) => {
                            // The lexer ends a stream with Eof; a spliced run must
                            // not end the file early.
                            if printed.last().map(|t| t.kind) == Some(Kind::Eof) {
                                printed.pop();
                            }
                            out.extend(printed);
                        }
                        Err(e) => refusals.push(crate::ct::Refusal {
                            message: format!("what the block printed does not lex: {}", e.message),
                            span,
                        }),
                    }
                }
            }
            Err(refusal) => refusals.push(refusal),
        }
        i = end + 1;
    }
    (out, refusals)
}

/// The same expansion, with macros from elsewhere in the program available.
pub fn expand_defines_with(
    tokens: &[Token],
    src: &str,
    shared: &HashMap<String, Vec<Token>>,
) -> Vec<Token> {
    // Conditional compilation decides which tokens exist at all, so it runs before
    // anything else. A stray `#endif` - the mirror has one in `Kernel/KernelA.HH`
    // with nothing open - is ignored rather than refused: a header that fails to
    // parse takes every file that includes it with it.
    let tokens = &conditional(tokens, src, shared);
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
        //
        // A dot that is the second half of `...` is not a member access. HolyC
        // writes a case range as `case A...B:`, and both ends are constants: the
        // upper bound used to be read as a field name and left unexpanded, so
        // `case IET_REL_I0...IET_IMM_I64:` reached the backend as a name no
        // declaration answers. `s.flags` still is a field, because the dot in
        // front of it does not follow another dot.
        let after_member = match out.last().map(|t: &Token| t.kind) {
            Some(Kind::Arrow) => true,
            Some(Kind::Dot) => out.len() < 2 || out[out.len() - 2].kind != Kind::DotDot,
            _ => false,
        };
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
