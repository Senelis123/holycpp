//! Include expansion tests. They build their own little tree in a temporary
//! directory, so the test says what the pass does without depending on the corpus.

use std::fs;
use std::path::PathBuf;

use holycpp::lexer::lex;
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

#[test]
fn an_object_like_define_is_replaced_by_its_body() {
    // `#define RT_I64 10` then `x=RT_I64;` has to become `x=10;`, or every use of a
    // constant is an unknown name.
    let src = "#define RT_I64 10\nI64 F()\n{\n  return RT_I64;\n}\n";
    let tokens = lex(src).expect("lex");
    let expanded = holycpp::preprocess::expand_defines(&tokens, src);
    let texts: Vec<&str> = expanded.iter().map(|t| t.text.as_str()).collect();
    assert!(!texts.contains(&"RT_I64"), "{:?}", texts);
    assert!(texts.contains(&"10"), "{:?}", texts);
}

#[test]
fn a_function_like_define_is_left_alone() {
    // `#define MAX(a,b) ...` needs argument substitution, which is not written yet.
    // Leaving the name in place is honest; expanding it wrongly is not.
    let src = "#define MAX(a,b) ((a)>(b)?(a):(b))\nI64 F()\n{\n  return MAX(1,2);\n}\n";
    let tokens = lex(src).expect("lex");
    let expanded = holycpp::preprocess::expand_defines(&tokens, src);
    let texts: Vec<&str> = expanded.iter().map(|t| t.text.as_str()).collect();
    assert!(texts.contains(&"MAX"), "{:?}", texts);
}

#[test]
fn a_define_that_continues_onto_the_next_line_expands_whole() {
    let src = "#define HAND_SQR \\\n  (30*30+20*20)\nI64 F()\n{\n  return HAND_SQR;\n}\n";
    let tokens = lex(src).expect("lex");
    let expanded = holycpp::preprocess::expand_defines(&tokens, src);
    let texts: Vec<&str> = expanded.iter().map(|t| t.text.as_str()).collect();
    assert!(!texts.contains(&"HAND_SQR"), "{:?}", texts);
    assert!(texts.contains(&"30"), "{:?}", texts);
    assert!(texts.contains(&"20"), "{:?}", texts);
}

#[test]
fn a_constant_from_another_file_reaches_this_one() {
    // TempleOS is one namespace: `#define RT_I64 10` lives in a kernel header and a
    // compiler file uses it without including anything.
    let src = "I64 F()\n{\n  return RT_I64;\n}\n";
    let tokens = lex(src).expect("lex");
    let mut shared = std::collections::HashMap::new();
    shared.insert("RT_I64".to_string(), lex("10").expect("lex"));
    let expanded = holycpp::preprocess::expand_defines_with(&tokens, src, &shared);
    let texts: Vec<&str> = expanded.iter().map(|t| t.text.as_str()).collect();
    assert!(!texts.contains(&"RT_I64"), "{:?}", texts);
    assert!(texts.contains(&"10"), "{:?}", texts);
}

#[test]
fn a_constant_from_another_file_is_not_pasted_next_to_a_string() {
    // `"A" CFG_DBG_DISTRO "B"` is a run of string literals; pasting 9 into it would
    // turn the string into a syntax error.
    let src = "U8 *S()\n{\n  return \"A\" CFG_DBG_DISTRO \"B\";\n}\n";
    let tokens = lex(src).expect("lex");
    let mut shared = std::collections::HashMap::new();
    shared.insert("CFG_DBG_DISTRO".to_string(), lex("9").expect("lex"));
    let expanded = holycpp::preprocess::expand_defines_with(&tokens, src, &shared);
    let texts: Vec<&str> = expanded.iter().map(|t| t.text.as_str()).collect();
    assert!(texts.contains(&"CFG_DBG_DISTRO"), "{:?}", texts);
}

#[test]
fn a_field_name_is_not_a_macro_use() {
    // `s.flags` names a field. Expanding a macro called `flags` there renames it.
    let src = "#define flags 3\nI64 F(CDoc *s)\n{\n  return s.flags;\n}\n";
    let tokens = lex(src).expect("lex");
    let expanded = holycpp::preprocess::expand_defines(&tokens, src);
    let texts: Vec<&str> = expanded.iter().map(|t| t.text.as_str()).collect();
    assert!(texts.contains(&"flags"), "{:?}", texts);
}

#[test]
fn a_define_whose_body_starts_with_a_bracket_is_a_constant() {
    // `#define BLK_SIZE (1<<9)` is a constant with a parenthesised body, not a
    // function-like macro. Reading it as one dropped the definition and
    // `return BLK_SIZE;` compiled to zero: wrong code with no diagnostic.
    let src = "#define BLK_SIZE (1<<9)\nI64 F()\n{\n  return BLK_SIZE;\n}\n";
    let tokens = lex(src).expect("lex");
    let expanded = holycpp::preprocess::expand_defines(&tokens, src);
    let texts: Vec<&str> = expanded.iter().map(|t| t.text.as_str()).collect();
    assert!(!texts.contains(&"BLK_SIZE"), "{:?}", texts);
    assert!(texts.contains(&"9"), "{:?}", texts);
}

#[test]
fn a_function_like_define_is_still_left_alone() {
    // The bracket that touches the name is what makes it function-like.
    let src = "#define ADD(a,b) ((a)+(b))\nI64 F()\n{\n  return ADD(1,2);\n}\n";
    let tokens = lex(src).expect("lex");
    let expanded = holycpp::preprocess::expand_defines(&tokens, src);
    let texts: Vec<&str> = expanded.iter().map(|t| t.text.as_str()).collect();
    assert!(texts.contains(&"ADD"), "{:?}", texts);
}

#[test]
fn a_constant_whose_body_is_text_is_pasted_next_to_a_literal() {
    // `#define FILEMASK_TXT FILEMASK_DD ";*.TXT*"` builds text from another text
    // constant and a literal. Pasting it inside a string run joins text, which is
    // what HolyC does; a number in that position would be a syntax error.
    let src = "#define FILEMASK_DD \"*\" \";*.DD*\"\n#define FILEMASK_TXT FILEMASK_DD \";*.TXT*\"\nU0 F()\n{\n  FileFind(FILEMASK_TXT);\n}\n";
    let tokens = lex(src).expect("lex");
    let expanded = holycpp::preprocess::expand_defines(&tokens, src);
    let texts: Vec<&str> = expanded.iter().map(|t| t.text.as_str()).collect();
    assert!(!texts.contains(&"FILEMASK_TXT"), "{:?}", texts);
    // The three literals are pasted side by side; joining them into one string is
    // the parser's and the backend's job, not the preprocessor's.
    let literals = expanded
        .iter()
        .filter(|t| t.kind == holycpp::token::Kind::Str)
        .count();
    assert_eq!(literals, 3, "{:?}", texts);
}

#[test]
fn the_directory_of_the_file_fills_in_dir() {
    // TempleOS code writes `Cd(__DIR__)` to work relative to its own place in the
    // tree, so the name has to become the directory as a string literal.
    let tokens =
        holycpp::preprocess::lex_source("Cd(__DIR__);\n", "/tree/Apps/Span/Span.HC").expect("lex");
    let strings: Vec<&str> = tokens
        .iter()
        .filter(|t| t.kind == holycpp::token::Kind::Str)
        .map(|t| t.text.as_str())
        .collect();
    assert_eq!(strings, vec!["\"/tree/Apps/Span\""], "{:?}", strings);
}

#[test]
fn the_untaken_arm_of_a_conditional_is_dropped() {
    // Both arms compiled was the silent wrong answer: two `main`s, and the linker
    // is the only thing that would have complained.
    let src = "#ifdef X\nI64 main(){ return 1; }\n#else\nI64 main(){ return 42; }\n#endif\n";
    let tokens = lex(src).expect("lex");
    let expanded = holycpp::preprocess::expand_defines(&tokens, src);
    let texts: Vec<&str> = expanded.iter().map(|t| t.text.as_str()).collect();
    assert!(texts.contains(&"42"), "{:?}", texts);
    assert!(!texts.contains(&"1"), "the untaken arm is still there: {:?}", texts);
}

#[test]
fn an_if_reads_a_macro_whose_body_is_zero() {
    // `#if MAKE_DBG` is the same question as `#if 0` once the macro is pasted in.
    let src = "#define MAKE_DBG 0\n#if MAKE_DBG\nI64 F(){ return 7; }\n#else\nI64 F(){ return 42; }\n#endif\n";
    let tokens = lex(src).expect("lex");
    let expanded = holycpp::preprocess::expand_defines(&tokens, src);
    let texts: Vec<&str> = expanded.iter().map(|t| t.text.as_str()).collect();
    assert!(texts.contains(&"42"), "{:?}", texts);
    assert!(!texts.contains(&"7"), "{:?}", texts);
}

#[test]
fn an_elif_takes_the_first_arm_that_is_true() {
    let src = "#define LEVEL 2\n#if LEVEL == 1\nI64 F(){ return 1; }\n#elif LEVEL == 2\nI64 F(){ return 42; }\n#else\nI64 F(){ return 3; }\n#endif\n";
    let tokens = lex(src).expect("lex");
    let expanded = holycpp::preprocess::expand_defines(&tokens, src);
    let texts: Vec<&str> = expanded.iter().map(|t| t.text.as_str()).collect();
    assert!(texts.contains(&"42"), "{:?}", texts);
    assert!(!texts.contains(&"3"), "{:?}", texts);
    // The `#if` line itself stays in the stream for the parser to skip, so counting
    // the arms is what says only one of them survived.
    assert_eq!(texts.iter().filter(|t| **t == "return").count(), 1, "{:?}", texts);
}

#[test]
fn a_stray_endif_leaves_the_code_around_it_alone() {
    // `Kernel/KernelA.HH` line 2807 closes nothing, and refusing it took the corpus
    // from 345 compiled files to 104.
    let src = "I64 F(){ return 42; }\n#endif\n";
    let tokens = lex(src).expect("lex");
    let expanded = holycpp::preprocess::expand_defines(&tokens, src);
    let texts: Vec<&str> = expanded.iter().map(|t| t.text.as_str()).collect();
    assert!(texts.contains(&"42"), "{:?}", texts);
}

#[test]
fn a_case_range_bound_is_a_macro_use() {
    // `case IET_REL_I0...IET_IMM_I64:` is a range, not a member access. The second
    // dot of `...` used to hide the upper bound from the expander, so the name
    // reached the backend with no declaration behind it.
    let src = "I64 F(I64 x)\n{\n  switch(x) {\n    case 1...IET_IMM_I64: return 1;\n  }\n  return 0;\n}\n";
    let tokens = lex(src).expect("lex");
    let mut shared = std::collections::HashMap::new();
    shared.insert("IET_IMM_I64".to_string(), lex("11").expect("lex"));
    let expanded = holycpp::preprocess::expand_defines_with(&tokens, src, &shared);
    let texts: Vec<&str> = expanded.iter().map(|t| t.text.as_str()).collect();
    assert!(!texts.contains(&"IET_IMM_I64"), "{:?}", texts);
    assert!(texts.contains(&"11"), "{:?}", texts);
}

#[test]
fn a_field_name_is_still_a_field_after_a_range_expands() {
    // The rule that hides a member name from the expander still holds everywhere
    // except on the dot that closes `...`.
    let src = "#define flags 3\nI64 F(I64 x,CDoc *s)\n{\n  switch(x) {\n    case 1...2: return s.flags;\n  }\n  return 0;\n}\n";
    let tokens = lex(src).expect("lex");
    let expanded = holycpp::preprocess::expand_defines(&tokens, src);
    let texts: Vec<&str> = expanded.iter().map(|t| t.text.as_str()).collect();
    assert!(texts.contains(&"flags"), "{:?}", texts);
}

#[test]
fn a_compile_time_block_is_replaced_by_what_it_printed() {
    // `#define D #exe{StreamPrint("\"x\"");}`: the macro's expansion is the text the
    // block printed, and it is produced where the name was used.
    let src = "#define D #exe{StreamPrint(\"\\\"x\\\"\");}\nU8 *s=D;\n";
    let tokens = lex(src).expect("lex");
    let expanded = holycpp::preprocess::expand_defines(&tokens, src);
    let (out, refusals) =
        holycpp::preprocess::run_exe(&expanded, holycpp::ct::Clock::pinned(0.0), "test.HC");
    assert!(refusals.is_empty(), "{:?}", refusals);
    let texts: Vec<&str> = out.iter().map(|t| t.text.as_str()).collect();
    assert!(!texts.contains(&"exe"), "{:?}", texts);
    assert!(texts.iter().any(|t| t.contains('x')), "{:?}", texts);
}

#[test]
fn a_compile_time_block_it_cannot_run_is_refused_with_its_line() {
    let src = "U0 F()\n{\n  #exe{Option(OPTf_GLBLS_ON_DATA_HEAP,ON);}\n}\n";
    let tokens = lex(src).expect("lex");
    let (_, refusals) =
        holycpp::preprocess::run_exe(&tokens, holycpp::ct::Clock::pinned(0.0), "test.HC");
    assert_eq!(refusals.len(), 1, "{:?}", refusals);
    assert_eq!(refusals[0].span.start.line, 3);
    assert!(refusals[0].message.contains("Option"), "{}", refusals[0].message);
}

#[test]
fn a_cd_before_an_include_moves_the_directory_it_resolves_against() {
    // `Kernel/Mem/MakeMem.HC` opens with `#exe {Cd(__DIR__);};`, includes its own
    // directory's headers, then `#exe {Cd("..");};` and includes the kernel's. Both
    // headers are named `Shared`, so which one the include means is the whole point.
    let dir = scratch("cd");
    let mem = dir.join("Mem");
    fs::create_dir_all(&mem).unwrap();
    fs::write(mem.join("Shared.HC"), "I64 own_dir;\n").unwrap();
    fs::write(dir.join("Shared.HC"), "I64 parent_dir;\n").unwrap();
    fs::write(
        mem.join("User.HC"),
        "#exe {Cd(__DIR__);};\n#include \"Shared\"\n#exe {Cd(\"..\");};\n#include \"Shared\"\n",
    )
    .unwrap();
    let expansion = expand(&mem.join("User.HC"), &[dir.clone()]);
    assert!(
        expansion.source.contains("own_dir"),
        "the first include is written against the file's own directory: {}",
        expansion.source
    );
    assert!(
        expansion.source.contains("parent_dir"),
        "the second include is written against the directory above: {}",
        expansion.source
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_cd_of_a_directory_the_pass_cannot_name_is_left_alone() {
    // `Cd("::/Demo")` names a directory only the running system knows; the include
    // pass must not pretend to have moved, and the block is refused when it runs.
    assert_eq!(holycpp::preprocess::cd_move("#exe {Cd(__DIR__);};"), Some(holycpp::preprocess::CdMove::Here));
    assert_eq!(holycpp::preprocess::cd_move("#exe {Cd(\"..\");};"), Some(holycpp::preprocess::CdMove::Up));
    assert_eq!(holycpp::preprocess::cd_move("#exe {Cd(\".\");};"), Some(holycpp::preprocess::CdMove::Same));
    assert_eq!(holycpp::preprocess::cd_move("#exe {Cd(\"::/Demo\");};"), None);
    assert_eq!(holycpp::preprocess::cd_move("#exe {Option(X,ON);};"), None);
}
