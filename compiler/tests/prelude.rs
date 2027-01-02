//! What a file may know about the rest of the tree.
//!
//! TempleOS compiles one `.HC` at a time, so a global written in a neighbouring
//! source is not visible to its neighbours; only headers travel. Getting this wrong
//! is silent: `Demo/Games/Maze.HC` declares `U32 text[TEXT_ROWS][TEXT_COLS]` and the
//! kernel's `CTextGlbls text` then looked like a `U32` to `CharDemo.HC` next door,
//! which reported `U32 has no field font`.

use std::path::{Path, PathBuf};
use std::process::Command;

fn tree(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("holycpp-prelude-{}-{}", name, std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for (file, body) in files {
        let path = dir.join(file);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(path, body).unwrap();
    }
    dir
}

/// The numbers from the `files` report: read, parsed, type-checked, compiled.
fn checked(dir: &Path) -> (usize, usize, usize, usize) {
    let out = Command::new(env!("CARGO_BIN_EXE_holycpp"))
        .arg("files")
        .arg(dir)
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    let first = text.lines().next().unwrap_or_default().to_string();
    let mut numbers = first
        .split(|c: char| !c.is_ascii_digit())
        .filter(|s| !s.is_empty())
        .map(|s| s.parse::<usize>().unwrap());
    (
        numbers.next().unwrap_or(0),
        numbers.next().unwrap_or(0),
        numbers.next().unwrap_or(0),
        numbers.next().unwrap_or(0),
    )
}

#[test]
fn a_header_outranks_a_source_in_the_files_own_directory() {
    // The header lives elsewhere in the tree and the clashing source sits next to the
    // user. Without the rule that lays headers out last, the nearer source wins and
    // `text` reads as a `U32`.
    let dir = tree(
        "header",
        &[
            (
                "Include/Lib.HH",
                "public class CTextGlbls {\n  U64 *font;\n};\n\npublic extern CTextGlbls text;\n",
            ),
            ("App/ZSource.HC", "U32 text[4][4];\n"),
            ("App/User.HC", "U0 UsesText()\n{\n  text.font = 0;\n}\n"),
        ],
    );
    // The fourth number matters: before the rule, the front end still accepted this
    // and the backend refused it with `U32 has no field font`, so a check on
    // type-checking alone would have missed it.
    assert_eq!(checked(&dir), (3, 3, 3, 3));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_source_beside_it_is_still_visible() {
    // The neighbour's functions and classes stay reachable: dropping sources from the
    // tree entirely cost 10 type-checked files and 311 compiled ones.
    let dir = tree(
        "source",
        &[
            ("Lib.HH", "public class CPoint {\n  I64 x, y;\n};\n"),
            ("Neighbour.HC", "U0 Helper(CPoint *p)\n{\n  p->x = 1;\n}\n"),
            ("ZUser.HC", "U0 UsesHelper()\n{\n  CPoint p;\n  Helper(&p);\n}\n"),
        ],
    );
    assert_eq!(checked(&dir), (3, 3, 3, 3));
    let _ = std::fs::remove_dir_all(&dir);
}

/// How many files the `project` report says failed to read or parse.
fn project_failures(dir: &Path) -> usize {
    let out = Command::new(env!("CARGO_BIN_EXE_holycpp"))
        .arg("project")
        .arg(dir)
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    text.lines()
        .find(|l| l.contains("failed to read or parse"))
        .and_then(|l| l.split_whitespace().next().and_then(|n| n.parse().ok()))
        .unwrap_or(usize::MAX)
}

#[test]
fn a_macro_whose_body_is_a_compile_time_block_is_not_pasted_into_another_file() {
    // `Kernel/KernelA.HH` has `#define __DATE__ #exe{StreamPrint("\"%D\"",Now);}`.
    // `project` parses the tree as one program and never runs a `#exe` block, so
    // pasting that body where `Demo/Directives.HC` writes `__DATE__` left a `#` where
    // an expression belongs and the file stopped parsing.
    let dir = tree(
        "exe-macro",
        &[
            (
                "Kernel/KernelA.HH",
                "#define __DATE__ #exe{StreamPrint(\"\\\"%D\\\"\",Now);}\n",
            ),
            (
                "Demo/Directives.HC",
                "U0 Directives()\n{\n  \"Date\\t:%s\\n\",__DATE__;\n}\n",
            ),
        ],
    );
    assert_eq!(project_failures(&dir), 0);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The two summary lines of the `project` report: the item counts and how many files
/// failed. The file paths are left out on purpose, so the same tree named two ways
/// can be compared.
fn project_summary(dir: &Path, relative: bool) -> String {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_holycpp"));
    if relative {
        cmd.current_dir(dir).arg("project").arg(".");
    } else {
        cmd.arg("project").arg(dir);
    }
    let out = cmd.output().unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    text.lines()
        .filter(|l| l.contains("items") || l.contains("failed to read or parse"))
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn the_tree_gives_the_same_numbers_named_absolutely_or_relatively() {
    // Two rules in this tree used to depend on how the path was spelled: the
    // kernel-global rule (`starts_with("Kernel/")` only matched a relative path) and
    // the sharing of a macro whose body is a `#exe` block. Both were silent, and both
    // showed up as a different number from the same tree. This is the check that says
    // the two spellings agree, over a tree that exercises both rules.
    let dir = tree(
        "spellings",
        &[
            (
                "Kernel/KernelA.HH",
                "#define __DATE__ #exe{StreamPrint(\"%D\",Now);}\n\
                 public class CTextGlbls {\n  U64 *font;\n};\n\
                 public extern CTextGlbls text;\n",
            ),
            ("Demo/Games/Maze.HC", "U32 text[4][4];\n"),
            (
                "Demo/Games/CharDemo.HC",
                "U0 UsesText()\n{\n  text.font = 0;\n  \"%d\",__DATE__;\n}\n",
            ),
        ],
    );
    assert_eq!(
        project_summary(&dir, false),
        project_summary(&dir, true),
        "the same tree named two ways must give the same numbers"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
