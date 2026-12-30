//! Include expansion tests. They build their own little tree in a temporary
//! directory, so the test says what the pass does without depending on the corpus.

use std::fs;
use std::path::PathBuf;

use holycpp::preprocess::{expand, includes_in};

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("holycpp-pre-{}-{}", name, std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn includes_are_found_with_their_line() {
    let src = "#help_index \"x\"\n#include \"A.HH\"\nU0 F()\n{\n}\n";
    let found = includes_in(src);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].path, "A.HH");
    assert_eq!(found[0].line, 2);
}

#[test]
fn an_included_file_is_spliced_in_before_the_code_that_uses_it() {
    let dir = scratch("splice");
    fs::write(dir.join("A.HH"), "class CPoint\n{\n  I64 x;\n};\n").unwrap();
    fs::write(dir.join("Main.HC"), "#include \"A.HH\"\nCPoint p;\n").unwrap();

    let out = expand(&dir.join("Main.HC"), &[]);
    assert!(out.missing.is_empty(), "{:?}", out.missing);
    assert!(out.source.contains("class CPoint"), "{}", out.source);
    let class_at = out.source.find("class CPoint").unwrap();
    let use_at = out.source.find("CPoint p;").unwrap();
    assert!(
        class_at < use_at,
        "the header must come first:\n{}",
        out.source
    );
    assert_eq!(out.expanded.len(), 1);
}

#[test]
fn a_missing_include_is_reported_and_not_silently_dropped() {
    let dir = scratch("missing");
    fs::write(dir.join("Main.HC"), "#include \"Nope.HH\"\nU0 F()\n{\n}\n").unwrap();
    let out = expand(&dir.join("Main.HC"), &[]);
    assert_eq!(out.missing.len(), 1, "{:?}", out.missing);
    assert_eq!(out.missing[0].path, "Nope.HH");
    assert!(
        out.source.contains("U0 F()"),
        "the rest still comes through"
    );
}

#[test]
fn a_search_path_resolves_the_mirror_prefix() {
    let dir = scratch("search");
    fs::create_dir_all(dir.join("mirror/Kernel")).unwrap();
    fs::write(dir.join("mirror/Kernel/KernelA.HH"), "I64 SysBase;\n").unwrap();
    fs::write(dir.join("Main.HC"), "#include \"::/Kernel/KernelA.HH\"\n").unwrap();

    let out = expand(&dir.join("Main.HC"), &[dir.join("mirror")]);
    assert!(out.missing.is_empty(), "{:?}", out.missing);
    assert!(out.source.contains("I64 SysBase;"), "{}", out.source);
}

#[test]
fn a_cycle_stops_instead_of_hanging() {
    let dir = scratch("cycle");
    fs::write(dir.join("A.HH"), "#include \"B.HH\"\nI64 A;\n").unwrap();
    fs::write(dir.join("B.HH"), "#include \"A.HH\"\nI64 B;\n").unwrap();
    let out = expand(&dir.join("A.HH"), &[]);
    assert!(out.source.contains("I64 A;"));
    assert!(out.source.contains("I64 B;"));
    assert!(out.source.contains("// cycle:"));
}
