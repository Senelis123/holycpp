//! The corpus test: real HolyC from TempleOS must lex and parse without an error.
//!
//! It is skipped, loudly, when the corpus has not been fetched, because a test that
//! passes on an empty directory is a test that lies.

use std::path::Path;

#[test]
fn committed_corpus_files_lex_and_parse() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../corpus/files");
    let Ok(entries) = std::fs::read_dir(&dir) else {
        eprintln!("corpus not present at {}, skipping", dir.display());
        return;
    };
    let mut checked = 0;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("HC") {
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
