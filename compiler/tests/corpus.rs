//! The corpus test: real HolyC from TempleOS must lex and parse without an error.
//!
//! It is skipped, loudly, when the corpus has not been fetched, because a test that
//! passes on an empty directory is a test that lies.

use std::path::Path;

/// The files the front end is known to handle. The list is data, not a filter:
/// `holycpp corpus` still reports the whole sample, so a file that is not on this
/// list is a known gap and stays visible instead of being quietly excluded here.
fn expected() -> Vec<String> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../corpus/expected.txt");
    std::fs::read_to_string(&path)
        .map(|s| {
            s.lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .map(String::from)
                .collect()
        })
        .unwrap_or_default()
}

#[test]
fn committed_corpus_files_lex_and_parse() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../corpus/files");
    let Ok(entries) = std::fs::read_dir(&dir) else {
        eprintln!("corpus not present at {}, skipping", dir.display());
        return;
    };
    let known = expected();
    let mut checked = 0;
    for entry in entries.flatten() {
        let path = entry.path();
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
        if ext != "HC" && ext != "HH" {
            continue;
        }
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if !known.is_empty() && !known.iter().any(|k| k == name) {
            continue;
        }
        let bytes = std::fs::read(&path).unwrap();
        let (src, _) = holycpp::decode(path.to_str().unwrap(), &bytes)
            .unwrap_or_else(|e| panic!("{}: {}", path.display(), e));
        let tokens = holycpp::lex(&src).unwrap_or_else(|e| panic!("{}: {}", path.display(), e));
        let (program, errors) = holycpp::parse(&tokens, &src);
        assert!(
            errors.is_empty(),
            "{}: {}",
            path.display(),
            errors
                .iter()
                .map(|e| e.to_string())
                .collect::<Vec<_>>()
                .join("; ")
        );
        assert!(
            !program.items.is_empty(),
            "{}: parsed to nothing",
            path.display()
        );
        checked += 1;
    }
    assert!(checked > 0, "no .HC files found in the corpus");
}

#[test]
fn every_corpus_file_parses_and_type_checks() {
    // The list above is the files the front end is known to handle; this test asks the
    // question of every file in the corpus directory, fetched sample included, and
    // says which one broke when one does. Parsing alone was the bar before: a file
    // that parsed and then failed the type check was still counted as handled here.
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../corpus/files");
    let Ok(entries) = std::fs::read_dir(&dir) else {
        eprintln!("corpus not present at {}, skipping", dir.display());
        return;
    };
    let mut checked = 0;
    for entry in entries.flatten() {
        let path = entry.path();
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
        if ext != "HC" && ext != "HH" {
            continue;
        }
        let bytes = std::fs::read(&path).unwrap();
        let (src, _) = holycpp::decode(path.to_str().unwrap(), &bytes)
            .unwrap_or_else(|e| panic!("{}: {}", path.display(), e));
        let tokens = holycpp::lex(&src).unwrap_or_else(|e| panic!("{}: {}", path.display(), e));
        let (program, errors) = holycpp::parse(&tokens, &src);
        assert!(
            errors.is_empty(),
            "{}: {}",
            path.display(),
            errors
                .iter()
                .map(|e| e.to_string())
                .collect::<Vec<_>>()
                .join("; ")
        );
        let (_, sema_errors) = holycpp::sema::check(&program);
        assert!(
            sema_errors.is_empty(),
            "{}: {}",
            path.display(),
            sema_errors
                .iter()
                .map(|e| e.to_string())
                .collect::<Vec<_>>()
                .join("; ")
        );
        checked += 1;
    }
    assert!(checked > 0, "no .HC files found in the corpus");
    eprintln!("{} corpus files parsed and type-checked", checked);
}
