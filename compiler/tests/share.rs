//! Which macro bodies the tree may share.
//!
//! Every rule here was learned from the corpus, and each has cost a file or a wrong
//! value when it was wrong, so each one is pinned.

use holycpp::share::is_constant_body;
use holycpp::token::{Kind, Span, Token};
use std::collections::{HashMap, HashSet};

fn tokens(src: &[(&str, Kind)]) -> Vec<Token> {
    src.iter()
        .map(|(text, kind)| Token::new(*kind, *text, Span::default()))
        .collect()
}

fn shared(names: &[&str]) -> HashMap<String, Vec<Token>> {
    names
        .iter()
        .map(|name| {
            (
                name.to_string(),
                tokens(&[("\"text\"", Kind::Str)]),
            )
        })
        .collect()
}

#[test]
fn a_literal_body_is_a_constant() {
    let body = tokens(&[("10", Kind::Int)]);
    assert!(is_constant_body(&body, &HashMap::new(), &HashSet::new()));
}

#[test]
fn a_parenthesised_expression_of_literals_is_a_constant() {
    // `#define BLK_SIZE (1<<9)`
    let body = tokens(&[
        ("(", Kind::LParen),
        ("1", Kind::Int),
        ("<<", Kind::Shl),
        ("9", Kind::Int),
        (")", Kind::RParen),
    ]);
    assert!(is_constant_body(&body, &HashMap::new(), &HashSet::new()));
}

#[test]
fn an_expression_without_parentheses_is_a_constant() {
    // `#define DOC_ATTR_DFT_TEXT WHITE<<4+BLACK`: both names are shared constants,
    // so the value is a number even though nobody wrote the parentheses.
    let body = tokens(&[
        ("WHITE", Kind::Ident),
        ("<<", Kind::Shl),
        ("4", Kind::Int),
        ("+", Kind::Plus),
        ("BLACK", Kind::Ident),
    ]);
    let known = shared(&["WHITE", "BLACK"]);
    assert!(is_constant_body(&body, &known, &HashSet::new()));
}

#[test]
fn a_body_with_a_name_from_nowhere_is_not_a_constant() {
    // A name that is not a constant could be a variable, and pasting it into another
    // file would change what the code does.
    let body = tokens(&[("some_global", Kind::Ident), ("+", Kind::Plus), ("1", Kind::Int)]);
    assert!(!is_constant_body(&body, &HashMap::new(), &HashSet::new()));
}

#[test]
fn a_text_body_is_a_constant() {
    // `#define FILEMASK_TXT FILEMASK_DD ";*.TXT*"` is text, and HolyC joins text.
    let body = tokens(&[("FILEMASK_DD", Kind::Ident), ("\";*.TXT*\"", Kind::Str)]);
    let known = shared(&["FILEMASK_DD"]);
    assert!(is_constant_body(&body, &known, &HashSet::new()));
}

#[test]
fn a_body_that_mentions_a_class_is_not_a_constant_on_its_own() {
    // `sizeof(CFAT32DirEntry)` needs the class laid out, which this rule cannot know,
    // so the body is left where it was written.
    let body = tokens(&[
        ("(", Kind::LParen),
        ("sizeof", Kind::Ident),
        ("CFAT32DirEntry", Kind::Ident),
        (")", Kind::RParen),
    ]);
    assert!(!is_constant_body(&body, &HashMap::new(), &HashSet::new()));
}
