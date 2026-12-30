//! The compile-time evaluator behind `DefinePrint`.
//!
//! TempleOS creates constants with a call that also prints, and the expressions
//! are written in terms of shared constants and a float-by-its-bits cast:
//! `DefinePrint("DCOS","%12.9f",HEX_SIDE*Cos(60.0/180*pi))`. These tests check the
//! folding itself; the corpus run checks that the whole tree then resolves the
//! names.

use holycpp::ast::Item;
use holycpp::consteval::{collect_in_items, Value};
use holycpp::lexer::lex;
use holycpp::parser::parse;
use std::collections::HashMap;

fn constants(src: &str) -> HashMap<String, Value> {
    let tokens = lex(src).expect("lex");
    let (program, errors) = parse(&tokens, src);
    assert!(errors.is_empty(), "parse errors: {:?}", errors);
    let mut known = HashMap::new();
    collect_in_items(&program.items, &mut known);
    known
}

#[test]
fn a_define_print_constant_is_folded_from_its_expression() {
    let known = constants(
        "U0 InitDefines()\n{\n  DefinePrint(\"DCOS\",\"%12.9f\",11*Cos(60.0/180*3.141592653589793));\n} InitDefines;\n",
    );
    let dcos = known.get("DCOS").expect("DCOS");
    assert!(!dcos.integer, "a %f constant is a float");
    assert!((dcos.v - 5.5).abs() < 1e-9, "got {}", dcos.v);
}

#[test]
fn a_float_written_as_its_bits_is_read_as_a_float() {
    // `0x400921FB54442D18(F64)` is how KernelA.HH:51 defines pi.
    let known =
        constants("U0 Init()\n{\n  DefinePrint(\"PI\",\"%f\",0x400921FB54442D18(F64));\n} Init;\n");
    let pi = known.get("PI").expect("PI");
    assert!((pi.v - std::f64::consts::PI).abs() < 1e-12, "got {}", pi.v);
}

#[test]
fn one_constant_can_be_built_from_another() {
    let known = constants(
        "U0 Init()\n{\n  DefinePrint(\"A\",\"%d\",6*7);\n  DefinePrint(\"B\",\"%d\",A+1);\n} Init;\n",
    );
    assert_eq!(known.get("A").map(|v| v.v), Some(42.0));
    assert_eq!(known.get("B").map(|v| v.v), Some(43.0));
}

#[test]
fn an_expression_that_needs_the_program_is_not_invented() {
    // A call this evaluator does not fold leaves the name out, so it stays an
    // unknown name in the backend rather than a wrong number.
    let known = constants("U0 Init()\n{\n  DefinePrint(\"X\",\"%d\",SomeFunction(3));\n} Init;\n");
    assert!(known.is_empty(), "{:?}", known.keys().collect::<Vec<_>>());
}

#[test]
fn a_define_print_without_a_literal_name_is_ignored() {
    let known = constants("U0 Init()\n{\n  DefinePrint(name,\"%d\",3);\n} Init;\n");
    assert!(known.is_empty());
}
