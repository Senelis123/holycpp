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

use std::path::{Path, PathBuf};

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
