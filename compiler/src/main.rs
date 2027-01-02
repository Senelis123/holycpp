//! The HolyC++ compiler.
//!
//! Phase 1 is the front end: `holycpp lex <file>` prints one token per line, and
//! `holycpp corpus <dir>` runs the lexer over a directory of real HolyC and reports
//! how many files it reads without an error. The second command is the one that
//! matters: it turns "the lexer works" into a number that can fall.

use std::process::ExitCode;

use holycpp::{ast, codegen, consteval, ct, decode, parser, preprocess, sema, share, token};

fn main() -> ExitCode {
    // A long chain of operators is a deep tree, and the backend walks it by recursion:
    // five thousand `+` terms overflowed the default stack and killed the compiler with
    // "has overflowed its stack" instead of compiling the file. The work runs on a
    // thread with room for it, which is what a batch compiler should do.
    let worker = std::thread::Builder::new()
        .stack_size(512 * 1024 * 1024)
        .spawn(run)
        .expect("the compiler thread could not be started");
    match worker.join() {
        Ok(code) => code,
        Err(_) => ExitCode::from(1),
    }
}

fn run() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("lex") => match args.get(2) {
            Some(path) => lex_file(path),
            None => usage(),
        },
        Some("corpus") => match args.get(2) {
            Some(dir) => corpus(dir, &include_dirs(&args)),
            None => usage(),
        },
        Some("parse") => match args.get(2) {
            Some(path) => parse_file(path),
            None => usage(),
        },
        Some("project") => match args.get(2) {
            Some(dir) => project(dir, &include_dirs(&args)),
            None => usage(),
        },
        Some("files") => match args.get(2) {
            Some(dir) => files_report(dir, &include_dirs(&args)),
            None => usage(),
        },
        Some("check") => match args.get(2) {
            Some(path) => check_file(path, &include_dirs(&args)),
            None => usage(),
        },
        Some("build") => match args.get(2) {
            Some(path) => build_file(path, &include_dirs(&args)),
            None => usage(),
        },
        Some("--version") => {
            println!("holycpp {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        Some(other) => {
            eprintln!("unknown command {:?}", other);
            usage()
        }
        None => usage(),
    }
}

fn usage() -> ExitCode {
    eprintln!("usage: holycpp lex <file>");
    eprintln!("       holycpp corpus <dir>");
    eprintln!("       holycpp parse <file>");
    eprintln!("       holycpp check <file>");
    eprintln!("       holycpp build <file>   # prints x86-64 assembler on stdout");
    eprintln!(
        "       holycpp project <dir>  # parse and check a whole tree as one program
       holycpp files <dir>    # per file: parsed, type-checked, compiled"
    );
    ExitCode::from(2)
}

/// The source of a file with its `#include`s spliced in, and the includes that could
/// not be found. Missing includes are reported to stderr: a header that quietly
/// disappears is how a compiler ends up "supporting" a file it cannot see.
fn load_expanded(path: &str, search: &[std::path::PathBuf]) -> Result<String, String> {
    let expansion = preprocess::expand(std::path::Path::new(path), search);
    for m in &expansion.missing {
        eprintln!("{}:{}: include not found: {}", path, m.line, m.path);
    }
    Ok(expansion.source)
}

fn include_dirs(args: &[String]) -> Vec<std::path::PathBuf> {
    let mut dirs = Vec::new();
    let mut i = 2;
    while i < args.len() {
        if args[i] == "--include" {
            if let Some(dir) = args.get(i + 1) {
                dirs.push(std::path::PathBuf::from(dir));
            }
            i += 2;
        } else {
            i += 1;
        }
    }
    dirs
}

/// Every name the program declares: functions, variables, parameters, classes,
/// fields, enums and typedefs. A macro whose name is declared somewhere is not a
/// constant for the whole tree, and sharing it would rewrite that declaration.
fn collect_declared(program: &ast::Program, out: &mut std::collections::HashSet<String>) {
    for item in &program.items {
        match item {
            ast::Item::Function(f) => {
                out.insert(f.name.clone());
                for p in &f.params {
                    if !p.name.is_empty() {
                        out.insert(p.name.clone());
                    }
                }
                // A local named like a constant in another file would have its
                // declaration rewritten, so locals count as declared names too.
                if let Some(body) = &f.body {
                    collect_locals(body, out);
                }
            }
            ast::Item::Decl(d) => {
                out.insert(d.name.clone());
            }
            ast::Item::Class(c) => {
                out.insert(c.name.clone());
            }
            ast::Item::Enum(e) => {
                if let Some(name) = &e.name {
                    out.insert(name.clone());
                }
            }
            ast::Item::Typedef { name, .. } => {
                out.insert(name.clone());
            }
            _ => {}
        }
    }
}

/// The names of every class and union the tree defines, which a constant's body may
/// mention in `sizeof(Class)` or `offset(Class.field)`.
fn collect_classes(program: &ast::Program, out: &mut std::collections::HashSet<String>) {
    for item in &program.items {
        if let ast::Item::Class(c) = item {
            if !c.name.is_empty() {
                out.insert(c.name.clone());
            }
        }
    }
}

/// `DefinePrint("NAME", ...)` makes NAME mean something in the file that calls it,
/// at run time. TempleOS uses it for the constants a file sets up for itself, and a
/// name defined that way belongs to its file: sharing a `#define` of the same name
/// from elsewhere pastes a number where that file means a string.
fn defineprint_names(tokens: &[token::Token], out: &mut std::collections::HashSet<String>) {
    for window in tokens.windows(3) {
        if window[0].kind == token::Kind::Ident
            && window[0].text == "DefinePrint"
            && window[1].kind == token::Kind::LParen
            && window[2].kind == token::Kind::Str
        {
            out.insert(window[2].text.clone());
        }
    }
}

/// Every name a statement declares, including inside nested blocks and loops.
fn collect_locals(stmt: &ast::Stmt, out: &mut std::collections::HashSet<String>) {
    match stmt {
        ast::Stmt::Block(items) => {
            for item in items {
                collect_locals(item, out);
            }
        }
        ast::Stmt::Decl(d) => {
            out.insert(d.name.clone());
        }
        ast::Stmt::If {
            then, otherwise, ..
        } => {
            collect_locals(then, out);
            if let Some(otherwise) = otherwise {
                collect_locals(otherwise, out);
            }
        }
        ast::Stmt::While { body, .. }
        | ast::Stmt::DoWhile { body, .. }
        | ast::Stmt::Switch { body, .. } => collect_locals(body, out),
        ast::Stmt::For { init, body, .. } => {
            if let Some(init) = init {
                collect_locals(init, out);
            }
            collect_locals(body, out);
        }
        ast::Stmt::Label(_, inner) => collect_locals(inner, out),
        _ => {}
    }
}

/// Pick the names that are one constant for the whole tree.
///
/// A name qualifies when every file that defines it agrees, no file declares it as
/// anything of its own, and its body is a literal or a parenthesised expression of
/// literals and other shared constants. The parentheses matter:
/// `(1<<BLK_SIZE_BITS)` can be pasted anywhere without the surrounding operators
/// changing what it means, and `1<<BLK_SIZE_BITS` cannot.
///
/// Spelling is not part of the rule. An earlier version shared only names in
/// capitals, which looked prudent and quietly excluded TempleOS's mixed-case
/// constants (`SCf_SHIFT`, and every `SCF_*` key flag written in terms of it). What
/// actually protects a file is the declared-name check and the two rules in the
/// preprocessor: a member access is not a macro use, and a name is not pasted next
/// to a string literal.

/// One constant map per directory: the agreed constants, plus the nearest local
/// definition of every name the files disagree about.
fn shared_per_dir(
    defined_dirs: &std::collections::HashMap<String, Vec<(String, Vec<token::Token>)>>,
    shared: &std::collections::HashMap<String, Vec<token::Token>>,
    declared: &std::collections::HashSet<String>,
    classes: &std::collections::HashSet<String>,
    runs_exe: bool,
) -> std::collections::HashMap<String, std::collections::HashMap<String, Vec<token::Token>>> {
    let mut by_dir: std::collections::HashMap<
        String,
        std::collections::HashMap<String, Vec<token::Token>>,
    > = std::collections::HashMap::new();
    let mut dirs: Vec<&String> = defined_dirs
        .values()
        .flat_map(|defs| defs.iter().map(|(dir, _)| dir))
        .collect();
    dirs.sort();
    dirs.dedup();
    for dir in dirs {
        let mut map = shared.clone();
        for (name, defs) in defined_dirs {
            if shared.contains_key(name) || declared.contains(name) {
                continue;
            }
            let mut best: Option<(u8, &Vec<token::Token>)> = None;
            for (d, body) in defs {
                let rank = if d == dir {
                    2
                } else if dir.starts_with(&format!("{}/", d)) {
                    1
                } else {
                    0
                };
                if rank == 0 {
                    continue;
                }
                if best.map(|(r, _)| rank > r).unwrap_or(true) {
                    best = Some((rank, body));
                }
            }
            if let Some((_, body)) = best {
                // A define whose body is a `#exe` block reaches this map from every
                // file that includes the header that writes it, so the directory it
                // is recorded under is the including file's, not the kernel's. It is
                // still a compile-time action rather than a value, and a pipeline
                // that does not run `#exe` must not paste it.
                let compile_time = share::is_compile_time_body(name, body);
                if (!compile_time && share::is_constant_body(body, shared, classes))
                    || (compile_time && runs_exe)
                {
                    map.insert(name.clone(), body.clone());
                }
            }
        }
        by_dir.insert(dir.clone(), map);
    }
    by_dir
}

fn select_shared(
    defined: &std::collections::HashMap<String, Option<Vec<token::Token>>>,
    declared: &std::collections::HashSet<String>,
    classes: &std::collections::HashSet<String>,
    runs_exe: bool,
) -> std::collections::HashMap<String, Vec<token::Token>> {
    let mut shared: std::collections::HashMap<String, Vec<token::Token>> =
        std::collections::HashMap::new();
    let mut candidates: Vec<(&String, &Vec<token::Token>)> = Vec::new();
    let watch = std::env::var("HOLYC_DEBUG_CONSTANT").unwrap_or_default();
    for (name, body) in defined {
        if !watch.is_empty() && *name == watch {
            eprintln!(
                "constant {}: declared={} defined={}",
                name,
                declared.contains(name),
                match body {
                    Some(b) =>
                        format!("{:?}", b.iter().map(|t| t.text.clone()).collect::<Vec<_>>()),
                    None => "files disagree".to_string(),
                }
            );
        }
        if declared.contains(name) {
            continue;
        }
        if let Some(body) = body {
            // `#define __DATE__ #exe{StreamPrint("\"%D\"",Now);}` is a macro whose
            // body is a compile-time block, not a value: it is worth sharing only
            // where the pipeline runs `#exe` afterwards. `project` parses the tree as
            // one program and never runs one, so pasting this body into
            // `Demo/Directives.HC`'s `__DATE__` left a `#` where an expression
            // belongs. There the name stays unresolved and counted, which is what it
            // is in a pipeline that cannot answer it.
            if !runs_exe && share::is_compile_time_body(name, body) {
                continue;
            }
            if !body.is_empty() {
                candidates.push((name, body));
            }
        }
    }
    // A constant may be written in terms of another one, so keep going until a
    // pass adds nothing.
    for _ in 0..8 {
        let before = shared.len();
        for (name, body) in &candidates {
            if shared.contains_key(*name) {
                continue;
            }
            if share::is_constant_body(body, &shared, classes) || share::is_compile_time_body(name, body)
            {
                shared.insert((*name).clone(), (*body).clone());
            }
        }
        if shared.len() == before {
            break;
        }
    }
    if !watch.is_empty() {
        eprintln!(
            "constant {}: shared={} candidates={}",
            watch,
            shared.contains_key(&watch),
            candidates.len()
        );
        if let Some((_, body)) = candidates.iter().find(|(n, _)| **n == watch) {
            eprintln!(
                "constant {}: body tokens {:?} constant_body={}",
                watch,
                body.iter()
                    .map(|t| (t.kind, t.text.clone()))
                    .collect::<Vec<_>>(),
                share::is_constant_body(body, &shared, classes)
            );
        }
    }
    shared
}

/// Whether a macro body can be pasted anywhere: a literal, or a parenthesised
/// expression built only from literals, operators and constants already shared.

fn load(path: &str) -> Result<String, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {}", path, e))?;
    decode(path, &bytes).map(|(src, _)| src)
}

fn lex_file(path: &str) -> ExitCode {
    let src = match load(path) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("{}", e);
            return ExitCode::from(1);
        }
    };
    match preprocess::lex_source(&src, path) {
        Ok(tokens) => {
            for t in &tokens {
                println!(
                    "{}:{} {:?} {:?}",
                    t.span.start.line, t.span.start.column, t.kind, t.text
                );
            }
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("{}: {}", path, e);
            ExitCode::from(1)
        }
    }
}

/// A whole tree, parsed and checked as one program.
///
/// This is how TempleOS is built: its source is one namespace compiled together, and
/// most files carry no `#include` at all because they expect everything else to be
/// there. Checking file by file measures the wrong thing; this measures the real one.
fn project(dir: &str, includes: &[std::path::PathBuf]) -> ExitCode {
    let mut files = Vec::new();
    if let Err(e) = collect(dir, &mut files) {
        eprintln!("{}: {}", dir, e);
        return ExitCode::from(1);
    }
    files.sort();
    let mut search = includes.to_vec();
    search.push(std::path::PathBuf::from(dir));

    let mut merged = ast::Program {
        items: Vec::new(),
        fn_sigs: ast::FnSigs::default(),
    };
    let mut failed = 0usize;
    let mut tokens_total = 0usize;
    // Macros stay inside the file that defines them, which is what the language
    // does: `#include` copies text, so a constant reaches another file only through
    // an include. Sharing them across the whole tree was tried twice, once for every
    // macro and once for the macro-shaped names only; both broke about fifty files,
    // because a name that is a macro in one file is a variable in another. A file
    // that wants another file's constants has to include it.
    // Two passes. The first reads, lexes and parses each file on its own, which is
    // how the tree says what every file declares and what constants it defines.
    let mut sources: Vec<(String, String, Vec<token::Token>)> = Vec::new();
    let mut declared: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut classes: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut defined: std::collections::HashMap<String, Option<Vec<token::Token>>> =
        std::collections::HashMap::new();
    let mut defined_dirs: std::collections::HashMap<String, Vec<(String, Vec<token::Token>)>> =
        std::collections::HashMap::new();
    for path in &files {
        let dir = tree_dir(path);
        let src = match load_expanded(path, &search) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("{}", e);
                failed += 1;
                continue;
            }
        };
        let tokens = match preprocess::lex_source(&src, path) {
            Ok(t) => t,
            Err(e) => {
                failed += 1;
                eprintln!("{}: {}", path, e);
                continue;
            }
        };
        let own = preprocess::expand_defines(&tokens, &src);
        let (program, errors) = parser::parse(&own, &src);
        if errors.is_empty() {
            collect_declared(&program, &mut declared);
            collect_classes(&program, &mut classes);
        }
        defineprint_names(&tokens, &mut declared);
        for (name, body) in preprocess::defines_in(&tokens, &src) {
            defined_dirs
                .entry(name.clone())
                .or_default()
                .push((dir.clone(), body.clone()));
            let text: Vec<String> = body.iter().map(|t| t.text.clone()).collect();
            match defined.get(&name) {
                None => {
                    defined.insert(name, Some(body));
                }
                Some(Some(previous)) => {
                    let previous: Vec<String> = previous.iter().map(|t| t.text.clone()).collect();
                    if previous != text {
                        // Two files disagree about the name, so it is not one
                        // constant for the tree and stays where it was defined.
                        defined.insert(name, None);
                    }
                }
                Some(None) => {}
            }
        }
        sources.push((path.clone(), src, tokens));
    }

    // A constant from anywhere in the tree is visible everywhere, which is how
    // TempleOS builds: one namespace, and most files carry no `#include` because
    // they expect the rest of the system to be present. The rule stays narrow on
    // purpose. A name is shared only when every file that defines it agrees, no
    // file declares it as anything, and its body is a literal. Sharing every macro
    // broke about fifty files twice, and this is the shape that survived: what is
    // shared is a number, not code.
    let shared = select_shared(&defined, &declared, &classes, false);

    let project_shared = shared_per_dir(&defined_dirs, &shared, &declared, &classes, false);
    for (path, src, tokens) in &sources {
        let dir = tree_dir(path);
        let map = project_shared.get(&dir).unwrap_or(&shared);
        let tokens = preprocess::expand_defines_with(tokens, src, map);
        tokens_total += tokens.len();
        let (program, errors) = parser::parse_with_types(&tokens, src, &classes);
        if errors.is_empty() {
            merged.fn_sigs.absorb(&program.fn_sigs);
            // The file a class and a function came from, before the merge loses it:
            // two files can define `class MyMass` with different fields, and the
            // file a function belongs to is what says which one it means.
            merged.items.extend(program.items.into_iter().map(|mut item| {
                match &mut item {
                    ast::Item::Class(c) => c.file = path.clone(),
                    ast::Item::Function(f) => f.file = path.clone(),
                    ast::Item::Decl(d) => d.file = path.clone(),
                    _ => {}
                }
                item
            }));
        } else {
            failed += 1;
            eprintln!("{}: {}", path, errors[0]);
            // A file that parsed on its own but not with the tree's constants says
            // one shared name is not a constant here. Find it by leaving names out
            // one at a time, which is what this hook is for.
            if std::env::var("HOLYC_DEBUG_TOKENS").is_ok() {
                let line = errors[0].span.start.line;
                let at = tokens
                    .iter()
                    .position(|t| t.span.start.line == line)
                    .unwrap_or(0);
                let start = at.saturating_sub(25);
                let window: Vec<String> = tokens[start..(at + 10).min(tokens.len())]
                    .iter()
                    .map(|t| t.text.clone())
                    .collect();
                eprintln!("tokens around {}: {}", line, window.join(" "));
            }
            if std::env::var("HOLYC_DEBUG_SHARED").is_ok() {
                let mut names: Vec<&String> = shared.keys().collect();
                names.sort();
                for name in names {
                    // One name at a time: a name that breaks the file on its own
                    // is the one to keep local.
                    let mut only = std::collections::HashMap::new();
                    if let Some(body) = shared.get(name) {
                        only.insert(name.clone(), body.clone());
                    }
                    let trial = preprocess::expand_defines_with(&tokens, src, &only);
                    if !parser::parse(&trial, src).1.is_empty() {
                        eprintln!("shared constant {} breaks this file", name);
                    }
                }
            }
        }
    }

    // `DefinePrint("DCOS",...)` creates a constant at compile time; in a whole-tree
    // build the value belongs to the program, so it is folded here once and added
    // as a global with a literal initializer.
    let mut project_constants: std::collections::HashMap<String, consteval::Value> =
        std::collections::HashMap::new();
    consteval::collect_in_items(&merged.items, &mut project_constants);
    for (name, value) in &project_constants {
        merged.items.push(ast::Item::Decl(ast::VarDecl {
            file: String::new(),
            name: name.clone(),
            ty: ast::Type {
                base: if value.integer { "I64" } else { "F64" }.to_string(),
                pointers: 0,
                array: None,
                more: Vec::new(),
                span: token::Span::default(),
            },
            init: Some(if value.integer {
                ast::Expr::Int(value.v as i64)
            } else {
                ast::Expr::Float(value.v)
            }),
            span: token::Span::default(),
        }));
    }

    let (stats, sema_errors) = sema::check(&merged);
    for e in sema_errors.iter().take(10) {
        eprintln!("sema: {}", e);
    }
    // Every semantic error, for asking what they are made of rather than guessing.
    if std::env::var("HOLYC_DEBUG_SEMA").is_ok() {
        for e in &sema_errors {
            eprintln!("sema-error: {}", e.message);
        }
    }
    // The names nobody defined, most frequent first. A count says how much is
    // missing; the names say whether the front end dropped something or the
    // definition is simply not in the tree.
    if std::env::var("HOLYC_DEBUG_UNRESOLVED").is_ok() {
        let mut names: Vec<(&String, &usize)> = stats.unresolved.iter().collect();
        names.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
        eprintln!(
            "unresolved names: {} distinct, {} uses",
            names.len(),
            stats.unresolved_names
        );
        for (name, count) in names.iter().take(200) {
            eprintln!("unresolved: {} {}", name, count);
        }
    }
    // The first ten errors say what broke first, not what breaks most. A grouped
    // tally says where the work is, which is what a whole-tree run is for.
    let mut sema_kinds: Vec<(String, usize)> = Vec::new();
    for e in &sema_errors {
        let text = e.message.clone();
        match sema_kinds.iter_mut().find(|(k, _)| *k == text) {
            Some((_, n)) => *n += 1,
            None => sema_kinds.push((text, 1)),
        }
    }
    sema_kinds.sort_by(|a, b| b.1.cmp(&a.1));
    for (text, count) in sema_kinds.iter().take(5) {
        println!("  {} x{}", text, count);
    }
    let (_, codegen_errors) = codegen::compile(&merged);
    let mut backend_kinds: Vec<(String, usize)> = Vec::new();
    for e in &codegen_errors {
        let text = e.message.clone();
        match backend_kinds.iter_mut().find(|(k, _)| *k == text) {
            Some((_, n)) => *n += 1,
            None => backend_kinds.push((text, 1)),
        }
    }
    backend_kinds.sort_by(|a, b| b.1.cmp(&a.1));
    for (text, count) in backend_kinds.iter().take(12) {
        println!("  backend: {} x{}", text, count);
    }
    println!(
        "{} files, {} tokens, {} items: {} functions, {} classes, {} globals, {} calls, {} members, {} unresolved names",
        files.len(),
        tokens_total,
        merged.items.len(),
        stats.functions,
        stats.classes,
        stats.globals,
        stats.calls_checked,
        stats.members_checked,
        stats.unresolved_names
    );
    // What a strict argument-type check would flag. Never an error, because the
    // corpus's answer is thousands of idioms; printed so the number is a measurement
    // anyone can repeat rather than a claim in a document.
    println!(
        "  strict argument types: {} class-vs-class, {} class-vs-scalar, {} scalar-vs-class",
        stats.strict_types[0], stats.strict_types[1], stats.strict_types[2]
    );
    println!(
        "{} files failed to read or parse, {} semantic errors, {} backend refusals",
        failed,
        sema_errors.len(),
        codegen_errors.len()
    );
    if failed == 0 && sema_errors.is_empty() {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}

/// One file, compiled to assembler on stdout. Warnings about constructs the backend
/// does not support go to stderr, and the exit code is non-zero if there were any:
/// the output is then incomplete, and saying so is the point.
/// The directory key for a path, without the `./` a walk of `.` puts in front.
///
/// The tree scan keys its preludes and its per-directory constants by the
/// directory it walked (`./Kernel`), while a single file is named without the
/// prefix (`Kernel/...`). Those two spellings have to be one key: when they were
/// not, a file built on its own was handed the empty prelude and every call to a
/// function declared in a header read as an unknown name.
fn tree_dir(path: &str) -> String {
    let dir = std::path::Path::new(path)
        .parent()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default();
    dir.strip_prefix("./").unwrap_or(&dir).to_string()
}

/// The root of the tree a file belongs to: the nearest directory above it that has
/// `Kernel/KernelA.HH`. A file is part of a tree even when the caller names only the
/// file, and the constants it uses (`RED`, `TEXT_COLS`, the `SCF_*` flags) live in
/// that header whether or not the file includes it.
fn tree_root(path: &str) -> Option<std::path::PathBuf> {
    let mut dir = std::path::Path::new(path).parent();
    while let Some(here) = dir {
        if here.join("Kernel").join("KernelA.HH").is_file() {
            // The last ancestor is the empty path, which names the current
            // directory: make it a real one so the tree scan can walk it.
            let found = if here.as_os_str().is_empty() {
                std::path::PathBuf::from(".")
            } else {
                here.to_path_buf()
            };
            return Some(found);
        }
        dir = here.parent();
    }
    None
}

fn build_file(path: &str, search: &[std::path::PathBuf]) -> ExitCode {
    // Building one file is building part of a tree: with no `--include` the tree is
    // found above the file, so its constants and classes reach it the way they do
    // in `holycpp files` instead of being refused as unknown names.
    let mut search: Vec<std::path::PathBuf> = search.to_vec();
    if search.is_empty() {
        if let Some(root) = tree_root(path) {
            search.push(root);
        }
    }
    let search = &search[..];
    // With `--include <dir>` the file is built as part of that tree: its constants,
    // classes and globals come from the tree the way they do in `holycpp files`, so
    // a name defined in a header beside it resolves instead of being refused.
    let mut shared: std::collections::HashMap<String, Vec<token::Token>> =
        std::collections::HashMap::new();
    let mut prelude = ast::Program {
        items: Vec::new(),
        fn_sigs: ast::FnSigs::default(),
    };
    if !search.is_empty() {
        let mut files: Vec<String> = Vec::new();
        for dir in search {
            if let Some(dir) = dir.to_str() {
                if collect(dir, &mut files).is_err() {
                    continue;
                }
            }
        }
        if !files.is_empty() {
            let dir = tree_dir(path);
            let (by_tree, by_dir, preludes, _classes) = tree_context(&files, search, true);
            shared = by_dir.get(&dir).cloned().unwrap_or(by_tree);
            if let Some(found) = preludes.get(&dir) {
                prelude = found.clone();
            }
        }
    }
    let src = match load_expanded(path, search) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("{}", e);
            return ExitCode::from(1);
        }
    };
    let tokens = match preprocess::lex_source(&src, path) {
        Ok(t) => preprocess::expand_defines_with(&t, &src, &shared),
        Err(e) => {
            eprintln!("{}: {}", path, e);
            return ExitCode::from(1);
        }
    };
    let (tokens, exe_refusals) = preprocess::run_exe(&tokens, ct::Clock::from_env_or_now(), path);
    if let Some(refusal) = exe_refusals.first() {
        eprintln!("{}: {}", path, refusal);
        return ExitCode::from(1);
    }
    let (program, parse_errors) = parser::parse(&tokens, &src);
    if !parse_errors.is_empty() {
        for e in parse_errors.iter().take(20) {
            eprintln!("{}: {}", path, e);
        }
        return ExitCode::from(1);
    }
    let (asm, errors) = codegen::Codegen::new().compile_with(&program, &prelude);
    print!("{}", asm);
    for e in errors.iter().take(20) {
        eprintln!("{}: {}", path, e);
    }
    if errors.is_empty() {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}

/// One file, parsed and checked. The counts say how much of the file the checker
/// could actually see: a call it could not resolve is not a pass, it is a name from
/// a header this compiler has not read yet.
fn check_file(path: &str, search: &[std::path::PathBuf]) -> ExitCode {
    let src = match load_expanded(path, search) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("{}", e);
            return ExitCode::from(1);
        }
    };
    let tokens = match preprocess::lex_source(&src, path) {
        Ok(t) => preprocess::expand_defines(&t, &src),
        Err(e) => {
            eprintln!("{}: {}", path, e);
            return ExitCode::from(1);
        }
    };
    let (program, parse_errors) = parser::parse(&tokens, &src);
    for e in parse_errors.iter().take(20) {
        eprintln!("{}: {}", path, e);
    }
    let (stats, errors) = sema::check(&program);
    for e in errors.iter().take(20) {
        eprintln!("{}: {}", path, e);
    }
    println!(
        "{}: {} functions, {} classes, {} globals, {} calls checked, {} members checked, {} unresolved names, {} errors",
        path,
        stats.functions,
        stats.classes,
        stats.globals,
        stats.calls_checked,
        stats.members_checked,
        stats.unresolved_names,
        errors.len()
    );
    if errors.is_empty() && parse_errors.is_empty() {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}

/// One file, parsed. The counts are the point: an item count of zero on a file
/// that clearly has functions is a parser that quietly gave up, and the errors
/// say where.
fn parse_file(path: &str) -> ExitCode {
    let src = match load(path) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("{}", e);
            return ExitCode::from(1);
        }
    };
    let tokens = match preprocess::lex_source(&src, path) {
        Ok(t) => preprocess::expand_defines(&t, &src),
        Err(e) => {
            eprintln!("{}: {}", path, e);
            return ExitCode::from(1);
        }
    };
    let (program, errors) = parser::parse(&tokens, &src);
    let counts = Counts::of(&program);
    for e in errors.iter().take(20) {
        eprintln!("{}: {}", path, e);
    }
    println!(
        "{}: {} items, {} functions, {} statements, {} errors",
        path,
        program.items.len(),
        counts.functions,
        counts.statements,
        errors.len()
    );
    if errors.is_empty() {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}

#[derive(Default)]
struct Counts {
    functions: usize,
    statements: usize,
}

impl Counts {
    fn of(program: &ast::Program) -> Counts {
        let mut counts = Counts::default();
        for item in &program.items {
            counts.item(item);
        }
        counts
    }

    fn item(&mut self, item: &ast::Item) {
        match item {
            ast::Item::Function(f) => {
                self.functions += 1;
                if let Some(body) = &f.body {
                    self.stmt(body);
                }
            }
            ast::Item::Stmt(s) => self.stmt(s),
            _ => {}
        }
    }

    fn stmt(&mut self, stmt: &ast::Stmt) {
        self.statements += 1;
        match stmt {
            ast::Stmt::Block(list) => {
                for s in list {
                    self.stmt(s);
                }
            }
            ast::Stmt::If {
                then, otherwise, ..
            } => {
                self.stmt(then);
                if let Some(o) = otherwise {
                    self.stmt(o);
                }
            }
            ast::Stmt::While { body, .. } | ast::Stmt::DoWhile { body, .. } => self.stmt(body),
            ast::Stmt::For { body, .. } => self.stmt(body),
            ast::Stmt::Switch { body, .. } => self.stmt(body),
            ast::Stmt::Label(_, inner) => self.stmt(inner),
            _ => {}
        }
    }
}

/// Every HolyC source under `dir`, lexed. A file that fails prints its first error
/// and counts against the total; the exit code is non-zero if any file failed, so
/// this can be a test rather than a report somebody has to read.
fn corpus(dir: &str, includes: &[std::path::PathBuf]) -> ExitCode {
    let mut files = Vec::new();
    if let Err(e) = collect(dir, &mut files) {
        eprintln!("{}: {}", dir, e);
        return ExitCode::from(1);
    }
    files.sort();
    let mut ok = 0usize;
    let mut failed = 0usize;
    let mut tokens = 0usize;
    let mut parsed = 0usize;
    let mut parse_failed = 0usize;
    let mut items = 0usize;
    let mut statements = 0usize;
    let mut checked = 0usize;
    let mut check_failed = 0usize;
    let mut functions = 0usize;
    let mut classes = 0usize;
    let mut calls = 0usize;
    let mut members = 0usize;
    let mut unresolved = 0usize;
    let mut compiled = 0usize;
    let mut backend_refused = 0usize;
    let mut backend_errors = 0usize;
    let mut search = includes.to_vec();
    search.push(std::path::PathBuf::from(dir));
    for path in &files {
        let src = match load_expanded(path, &search) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("{}", e);
                failed += 1;
                continue;
            }
        };
        match preprocess::lex_source(&src, path) {
            Ok(t) => {
                ok += 1;
                tokens += t.len();
                let (program, errors) = parser::parse(&t, &src);
                let counts = Counts::of(&program);
                items += program.items.len();
                statements += counts.statements;
                if errors.is_empty() {
                    parsed += 1;
                    let (stats, sema_errors) = sema::check(&program);
                    functions += stats.functions;
                    classes += stats.classes;
                    calls += stats.calls_checked;
                    members += stats.members_checked;
                    unresolved += stats.unresolved_names;
                    if sema_errors.is_empty() {
                        checked += 1;
                        // The backend's own score: how many files it accepts whole.
                        // A file it refuses is not a failure of the front end, it is
                        // the honest measure of how much language the backend has.
                        let (_, codegen_errors) = codegen::compile(&program);
                        if codegen_errors.is_empty() {
                            compiled += 1;
                        } else {
                            backend_refused += 1;
                            backend_errors += codegen_errors.len();
                        }
                    } else {
                        check_failed += 1;
                        eprintln!("{}: {}", path, sema_errors[0]);
                    }
                } else {
                    parse_failed += 1;
                    eprintln!("{}: {}", path, errors[0]);
                }
            }
            Err(e) => {
                failed += 1;
                eprintln!("{}: {}", path, e);
            }
        }
    }
    println!(
        "lexed {}/{} files, {} tokens, {} failed",
        ok,
        files.len(),
        tokens,
        failed
    );
    println!(
        "parsed {}/{} files, {} items, {} statements, {} failed",
        parsed,
        files.len(),
        items,
        statements,
        parse_failed
    );
    println!(
        "checked {}/{} files, {} functions, {} classes, {} calls, {} members, {} unresolved names, {} failed",
        checked,
        files.len(),
        functions,
        classes,
        calls,
        members,
        unresolved,
        check_failed
    );
    println!(
        "compiled {}/{} files to x86-64, {} refused ({} unsupported constructs)",
        compiled,
        files.len(),
        backend_refused,
        backend_errors
    );
    if failed > 0 || parse_failed > 0 || check_failed > 0 {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}

fn collect(dir: &str, out: &mut Vec<String>) -> std::io::Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_dir() {
            collect(path.to_str().unwrap_or_default(), out)?;
        } else if matches!(
            path.extension()
                .and_then(|e| e.to_str())
                .map(str::to_ascii_lowercase)
                .as_deref(),
            Some("hc") | Some("hh") | Some("hcp") | Some("hcpp")
        ) {
            out.push(path.to_string_lossy().into_owned());
        }
    }
    Ok(())
}

/// Per file, how far each stage gets. A whole-tree run says how much of the
/// language is understood; this says how many files become code on their own,
/// which is the number that moves when the backend grows.
/// The constants every file in a tree agrees on, by the same rule `project` uses:
/// literal bodies, capitals or a Greek letter, the same body everywhere, and no
/// file declaring the name as anything of its own.
fn tree_context(
    paths: &[String],
    search: &[std::path::PathBuf],
    runs_exe: bool,
) -> (
    std::collections::HashMap<String, Vec<token::Token>>,
    std::collections::HashMap<String, std::collections::HashMap<String, Vec<token::Token>>>,
    std::collections::HashMap<String, ast::Program>,
    std::collections::HashSet<String>,
) {
    let mut declared: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut classes: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut defined: std::collections::HashMap<String, Option<Vec<token::Token>>> =
        std::collections::HashMap::new();
    // `DefinePrint("DCOS","%12.9f",...)` creates a constant at compile time, and
    // the whole tree can use it afterwards. These are folded from the expressions
    // in the corpus itself; a value that cannot be folded stays absent.
    let mut constants: std::collections::HashMap<String, consteval::Value> =
        std::collections::HashMap::new();
    // Every definition of a macro, with the directory it came from. When two files
    // disagree about a name it is not one constant for the tree, but it can still
    // be a constant for the code written beside it: `PREC_TERM` is 0x04 in
    // Compiler/CompilerA.HH and 1 in Demo/Lectures/MiniCompiler.HC.
    let mut defined_dirs: std::collections::HashMap<String, Vec<(String, Vec<token::Token>)>> =
        std::collections::HashMap::new();
    // The flag says whether the definition came from a header. A header outranks a
    // `.HC` source of the same name: TempleOS compiles one source at a time, so
    // `U32 text[TEXT_ROWS][TEXT_COLS]` in `Demo/Games/Maze.HC` must not hide the
    // kernel's `CTextGlbls text` from `CharDemo.HC` beside it.
    let mut tree_items: Vec<(String, bool, ast::Item)> = Vec::new();
    for path in paths {
        let Ok(src) = load_expanded(path, search) else {
            continue;
        };
        let dir = tree_dir(path);
        let is_header = std::path::Path::new(path)
            .extension()
            .map(|e| e.eq_ignore_ascii_case("HH"))
            .unwrap_or(false);
        let Ok(tokens) = preprocess::lex_source(&src, path) else {
            continue;
        };
        let own = preprocess::expand_defines(&tokens, &src);
        let (program, errors) = parser::parse(&own, &src);
        if errors.is_empty() {
            collect_declared(&program, &mut declared);
            collect_classes(&program, &mut classes);
            defineprint_names(&tokens, &mut declared);
            consteval::collect_in_items(&program.items, &mut constants);
            // The rest of the tree is what this file is allowed to know about: its
            // classes, its globals and its signatures. Only headers travel: TempleOS
            // compiles one `.HC` at a time, so a global in a neighbouring source is
            // not visible. `Demo/Games/Maze.HC` declares `U32 text[TEXT_ROWS][TEXT_COLS]`
            // and that was hiding the kernel's `CTextGlbls text` from `CharDemo.HC`
            // beside it, which then reported `U32 has no field font`.
            tree_items.extend(program.items.iter().filter_map(|item| {
                let mut kept = match item {
                    ast::Item::Class(_) | ast::Item::Decl(_) => Some(item.clone()),
                    ast::Item::Function(f) => Some(ast::Item::Function(ast::Function {
                        body: None,
                        ..f.clone()
                    })),
                    _ => None,
                };
                // The prelude keeps the file each item came from, so a file that
                // defines its own `MyMass` is not handed a header's `MyMass`.
                if let Some(item) = kept.as_mut() {
                    match item {
                        ast::Item::Class(c) => c.file = path.clone(),
                        ast::Item::Function(f) => f.file = path.clone(),
                        ast::Item::Decl(d) => d.file = path.clone(),
                        _ => {}
                    }
                }
                kept.map(|item| (dir.clone(), is_header, item))
            }));
        }
        for (name, body) in preprocess::defines_in(&tokens, &src) {
            defined_dirs
                .entry(name.clone())
                .or_default()
                .push((dir.clone(), body.clone()));
            let text: Vec<String> = body.iter().map(|t| t.text.clone()).collect();
            match defined.get(&name) {
                None => {
                    defined.insert(name, Some(body));
                }
                Some(Some(previous)) => {
                    let previous: Vec<String> = previous.iter().map(|t| t.text.clone()).collect();
                    if previous != text {
                        defined.insert(name, None);
                    }
                }
                Some(None) => {}
            }
        }
    }
    let shared = select_shared(&defined, &declared, &classes, runs_exe);

    let shared_by_dir = shared_per_dir(&defined_dirs, &shared, &declared, &classes, runs_exe);

    // A second pass with the tree's constants pasted in, so `DefinePrint` calls can
    // be folded: their expressions are written in terms of shared constants like
    // `HEX_SIDE` and `pi`, which the first pass has not expanded yet.
    for path in paths {
        let Ok(src) = load_expanded(path, search) else {
            continue;
        };
        let Ok(tokens) = preprocess::lex_source(&src, path) else {
            continue;
        };
        let tokens = preprocess::expand_defines_with(&tokens, &src, &shared);
        let (program, errors) = parser::parse(&tokens, &src);
        if errors.is_empty() {
            consteval::collect_in_items(&program.items, &mut constants);
        }
    }
    // A class name can be defined in several files, each in its own program:
    // `Unit` is a game piece in one app and a font unit in another. A file sees the
    // rest of the tree first and then its own directory's definitions, so the ones
    // written next to it win.
    let mut dirs: Vec<String> = tree_items.iter().map(|(dir, _, _)| dir.clone()).collect();
    dirs.sort();
    dirs.dedup();
    let mut preludes: std::collections::HashMap<String, ast::Program> =
        std::collections::HashMap::new();
    for dir in &dirs {
        // Nearest definitions win: a file's own directory first, then the
        // directories above it, then the rest of the tree. `class Unit` is a
        // checkers piece in Demo/Games and a soldier in Apps/ToTheFront, and the
        // code in ToTheFront/AIs must see the soldier.
        // A class defined in the file's own directory wins outright: the other
        // five `class MySpring` definitions in the tree are dropped, because the
        // one laid out last is the one every later lookup uses and SpanMain.HC was
        // reading a 16-field MySpring from another app instead of the 23-field one
        // in Span.HH beside it. Only classes are dropped this way: globals of the
        // same name are declared all over the tree and collapsing them cost five
        // files when it was tried.
        let own_classes: std::collections::HashSet<String> = tree_items
            .iter()
            .filter(|(d, _, _)| d == dir)
            .filter_map(|(_, _, item)| match item {
                ast::Item::Class(c) => Some(c.name.clone()),
                _ => None,
            })
            .collect();
        let mut items: Vec<ast::Item> = Vec::new();
        for rank in 0..3 {
            items.extend(tree_items.iter().filter_map(|(d, header, item)| {
                let distance = if d == dir {
                    2
                } else if dir.starts_with(&format!("{}/", d)) {
                    1
                } else {
                    0
                };
                if distance != rank || *header {
                    return None;
                }
                if rank < 2 {
                    if let ast::Item::Class(c) = item {
                        if own_classes.contains(&c.name) {
                            return None;
                        }
                    }
                }
                Some(item.clone())
            }));
        }
        // Headers last, in the same distance order: a declaration in a header wins
        // over a same-named one in a source file.
        for rank in 0..3 {
            items.extend(tree_items.iter().filter_map(|(d, header, item)| {
                let distance = if d == dir {
                    2
                } else if dir.starts_with(&format!("{}/", d)) {
                    1
                } else {
                    0
                };
                if distance != rank || !*header {
                    return None;
                }
                if rank < 2 {
                    if let ast::Item::Class(c) = item {
                        if own_classes.contains(&c.name) {
                            return None;
                        }
                    }
                }
                Some(item.clone())
            }));
        }
        for (name, value) in &constants {
            items.push(ast::Item::Decl(ast::VarDecl {
                file: String::new(),
                name: name.clone(),
                ty: ast::Type {
                    base: if value.integer { "I64" } else { "F64" }.to_string(),
                    pointers: 0,
                    array: None,
                    more: Vec::new(),
                    span: token::Span::default(),
                },
                init: Some(if value.integer {
                    ast::Expr::Int(value.v as i64)
                } else {
                    ast::Expr::Float(value.v)
                }),
                span: token::Span::default(),
            }));
        }
        preludes.insert(
            dir.clone(),
            ast::Program {
                items,
                fn_sigs: ast::FnSigs::default(),
            },
        );
    }
    if std::env::var("HOLYC_DEBUG_CONSTANT").is_ok() {
        eprintln!("defineprint constants: {}", constants.len());
        for (name, v) in &constants {
            eprintln!("  {} = {}", name, v.v);
        }
    }
    (shared, shared_by_dir, preludes, classes)
}

fn files_report(dir: &str, includes: &[std::path::PathBuf]) -> ExitCode {
    let mut paths = Vec::new();
    if let Err(e) = collect(dir, &mut paths) {
        eprintln!("{}: {}", dir, e);
        return ExitCode::from(1);
    }
    paths.sort();
    let mut search = includes.to_vec();
    search.push(std::path::PathBuf::from(dir));
    // The constants the whole tree agrees on, so a file compiled on its own still
    // sees what TempleOS would have shown it. This is the same rule `project`
    // uses, and it is what turns "one file alone" into "one file in its system".
    let (shared, shared_by_dir, preludes, classes) = tree_context(&paths, &search, true);
    let (mut read, mut parsed, mut checked, mut built) = (0usize, 0usize, 0usize, 0usize);
    let mut first_exe_failure: Option<String> = None;
    let clock = ct::Clock::from_env_or_now();
    let mut first_parse_failure: Option<String> = None;
    let mut first_sema_failure: Option<String> = None;
    let mut first_build_failure: Option<String> = None;
    let mut refusals: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    let mut first_refusals: std::collections::HashMap<String, usize> =
        std::collections::HashMap::new();
    // What the compile-time pass refused, by kind. The first refusal says where the
    // work starts; this says what the whole tree is waiting on, which is the
    // difference between "nine files do not parse" and "seven of them want the
    // running system's configuration".
    let mut exe_kinds: std::collections::HashMap<String, usize> =
        std::collections::HashMap::new();
    for path in &paths {
        let Ok(src) = load_expanded(path, &search) else {
            continue;
        };
        read += 1;
        let Ok(tokens) = preprocess::lex_source(&src, path) else {
            continue;
        };
        let dir = tree_dir(path);
        let map = shared_by_dir.get(&dir).unwrap_or(&shared);
        let tokens = preprocess::expand_defines_with(&tokens, &src, map);
        // `#exe{...}` runs here, after macro expansion, so a macro body means the
        // place it was used. A block this compiler cannot run stops the file on
        // that line: compiling without it is the silent drop this exists to stop.
        let (tokens, exe_refusals) = preprocess::run_exe(&tokens, clock, path);
        if let Some(refusal) = exe_refusals.first() {
            // Every `#exe` block a file stops on, not just the first: a file that
            // refuses is one of the eleven `holycpp files` leaves unparsed, and the
            // list says which kind of compile-time answer is missing.
            if std::env::var("HOLYC_DEBUG_EXE").is_ok() {
                for r in &exe_refusals {
                    eprintln!("EXE {}: {}", path, r);
                }
            }
            for r in &exe_refusals {
                *exe_kinds.entry(r.message.clone()).or_insert(0usize) += 1;
            }
            first_exe_failure.get_or_insert(format!("{}: {}", path, refusal));
            continue;
        }
        let (program, errors) = parser::parse_with_types(&tokens, &src, &classes);
        if !errors.is_empty() {
            first_parse_failure.get_or_insert(format!("{}: {}", path, errors[0]));
            continue;
        }
        parsed += 1;
        let dir = tree_dir(path);
        let empty = ast::Program {
            items: Vec::new(),
            fn_sigs: ast::FnSigs::default(),
        };
        let prelude = preludes.get(&dir).unwrap_or(&empty);
        let (_, sema_errors) = sema::check_with(&program, &[prelude]);
        if !sema_errors.is_empty() {
            first_sema_failure.get_or_insert(format!("{}: {}", path, sema_errors[0]));
            continue;
        }
        checked += 1;
        if std::env::var("HOLYC_DEBUG_LAYOUT").is_ok() {
            eprintln!("file {}", path);
        }
        let (asm, codegen_errors) = codegen::Codegen::new().compile_with(&program, prelude);
        // `HOLYC_ASM_DIR` writes every file's assembler out, so the number "compiled to
        // assembly" can be checked by an assembler instead of trusted. A backend that
        // emits text the assembler rejects has not compiled anything.
        if let Ok(out) = std::env::var("HOLYC_ASM_DIR") {
            if codegen_errors.is_empty() {
                // The tree walk names files `./Kernel/KernelA.HH`, and a leading
                // dot made every output a hidden file: `ls` and a shell glob saw
                // none of them.
                let name = path
                    .trim_start_matches("./")
                    .trim_start_matches('/')
                    .replace(['/', '\\'], "__");
                let _ = std::fs::create_dir_all(&out);
                let _ = std::fs::write(std::path::Path::new(&out).join(name + ".s"), &asm);
            }
        }
        if !codegen_errors.is_empty() {
            first_build_failure.get_or_insert(format!("{}: {}", path, codegen_errors[0]));
            // Which refusal is the *first* one a file hits says where a single fix
            // would turn a whole file into assembler; the total says where the mass
            // is. Both are printed because they point at different work.
            *first_refusals
                .entry(codegen_errors[0].message.clone())
                .or_insert(0usize) += 1;
            if std::env::var("HOLYC_DEBUG_FILES").is_ok() {
                eprintln!("{}: {}", path, codegen_errors[0].message);
            }
            // What the backend refuses across the whole tree, not just the first
            // file to trip: the first failure says where the work starts, this says
            // where most of it is.
            for e in &codegen_errors {
                *refusals.entry(e.message.clone()).or_insert(0usize) += 1;
            }
            continue;
        }
        built += 1;
    }
    println!(
        "{} files read, {} parsed, {} type-checked, {} compiled to assembly",
        read, parsed, checked, built
    );
    let mut refusal_kinds: Vec<(&String, &usize)> = refusals.iter().collect();
    refusal_kinds.sort_by(|a, b| b.1.cmp(a.1));
    for (text, count) in refusal_kinds.iter().take(12) {
        println!("  backend: {} x{}", text, count);
    }
    let mut first_kinds: Vec<(&String, &usize)> = first_refusals.iter().collect();
    first_kinds.sort_by(|a, b| b.1.cmp(a.1));
    for (text, count) in first_kinds.iter().take(5) {
        println!("  blocks a file: {} x{}", text, count);
    }
    let mut exe_sorted: Vec<(&String, &usize)> = exe_kinds.iter().collect();
    exe_sorted.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
    for (text, count) in exe_sorted.iter().take(6) {
        println!("  compile-time: {} x{}", text, count);
    }
    for (label, failure) in [
        ("first compile-time failure", &first_exe_failure),
        ("first parse failure", &first_parse_failure),
        ("first semantic failure", &first_sema_failure),
        ("first backend failure", &first_build_failure),
    ] {
        if let Some(text) = failure {
            println!("  {}: {}", label, text);
        }
    }
    ExitCode::SUCCESS
}
