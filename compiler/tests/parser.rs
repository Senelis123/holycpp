//! Parser tests. Each one is a shape that TempleOS code actually uses, because a
//! parser that only passes its own examples proves nothing about the language it
//! claims to read.

use holycpp::ast::{Expr, Item, Stmt};
use holycpp::lexer::lex;
use holycpp::parser::parse;

fn items(src: &str) -> Vec<Item> {
    let tokens = lex(src).expect("lex");
    let (program, errors) = parse(&tokens, src);
    assert!(errors.is_empty(), "unexpected errors: {:?}", errors);
    program.items
}

fn errors(src: &str) -> usize {
    let tokens = lex(src).expect("lex");
    let (_, errors) = parse(&tokens, src);
    errors.len()
}

#[test]
fn function_definition() {
    let items = items("U0 Main()\n{\n  return;\n}\n");
    match &items[0] {
        Item::Function(f) => {
            assert_eq!(f.name, "Main");
            assert_eq!(f.ret.base, "U0");
            assert!(f.body.is_some());
        }
        other => panic!("expected a function, got {:?}", other),
    }
}

#[test]
fn function_with_parameters_and_defaults() {
    let items = items("public CDoc *DocRead(U8 *name=NULL,I64 flags=0)\n{\n}\n");
    match &items[0] {
        Item::Function(f) => {
            assert_eq!(f.params.len(), 2);
            assert_eq!(f.params[0].ty.pointers, 1);
            assert!(f.params[0].default.is_some());
        }
        other => panic!("expected a function, got {:?}", other),
    }
}

#[test]
fn multiple_declarators_share_a_type() {
    let items = items("U8 *in_ptr,*in_start,*st2;\n");
    assert_eq!(items.len(), 3);
    for item in &items {
        match item {
            Item::Decl(d) => assert_eq!(d.ty.pointers, 1),
            other => panic!("expected a declaration, got {:?}", other),
        }
    }
}

#[test]
fn top_level_statement_is_an_item() {
    // HolyC runs this while compiling; it is not a mistake.
    let items = items("if (!FileFind(\"~/TimeClock\",,FUF_JUST_DIRS)) {\n}\n");
    assert!(matches!(items[0], Item::Stmt(Stmt::If { .. })));
}

#[test]
fn cast_is_written_after_the_value() {
    // `ptr(I64 *)` is `(I64 *)ptr`, which no C parser would guess.
    let items = items("U0 F()\n{\n  cnt=*ptr(I64 *)++;\n}\n");
    let Item::Function(f) = &items[0] else {
        panic!("expected a function");
    };
    let Some(Stmt::Block(body)) = &f.body else {
        panic!("expected a block");
    };
    let Stmt::Expr(Expr::Assign { rhs, .. }) = &body[0] else {
        panic!("expected an assignment, got {:?}", body[0]);
    };
    assert!(format!("{:?}", rhs).contains("Cast"));
}

#[test]
fn print_statement_is_a_comma_expression() {
    let items = items("U0 F()\n{\n  \"value %d\\n\",x;\n}\n");
    let Item::Function(f) = &items[0] else {
        panic!("expected a function");
    };
    let Some(Stmt::Block(body)) = &f.body else {
        panic!("expected a block");
    };
    assert!(matches!(&body[0], Stmt::Expr(Expr::Comma(_))));
}

#[test]
fn doldoc_inside_a_string_keeps_the_string_whole() {
    let src = "U0 F()\n{\n  RawPrint(4000,\"!!! Requires $TX,\"512Meg\",D=\"DD\"$ of RAM\");\n}\n";
    let items = items(src);
    assert!(matches!(items[0], Item::Function(_)));
}

#[test]
fn class_definition_and_use() {
    let items = items("class CFoo\n{\n  I64 a;\n  U8 *p;\n};\nCFoo *foo;\n");
    match &items[0] {
        Item::Class(c) => {
            assert_eq!(c.name, "CFoo");
            assert_eq!(c.fields.len(), 2);
        }
        other => panic!("expected a class, got {:?}", other),
    }
    match &items[1] {
        Item::Decl(d) => {
            assert_eq!(d.ty.base, "CFoo");
            assert_eq!(d.ty.pointers, 1);
        }
        other => panic!("expected a declaration, got {:?}", other),
    }
}

#[test]
fn assembly_mnemonics_stand_alone_in_a_body() {
    let items = items("U0 F()\n{\n  PUSHFD\n  CLI\n  POPFD\n}\n");
    assert!(matches!(items[0], Item::Function(_)));
}

#[test]
fn directive_is_kept_whole() {
    let items = items("#help_index \"Doc/DolDoc;\"\\\n\t\"Doc\"\nU0 F()\n{\n}\n");
    match &items[0] {
        Item::Directive { name, .. } => assert_eq!(name, "help_index"),
        other => panic!("expected a directive, got {:?}", other),
    }
    assert!(matches!(items[1], Item::Function(_)));
}

#[test]
fn switch_with_cases() {
    let items =
        items("U0 F(I64 x)\n{\n  switch (x) {\n    case 1: break;\n    default: break;\n  }\n}\n");
    let Item::Function(f) = &items[0] else {
        panic!("expected a function");
    };
    let Some(Stmt::Block(body)) = &f.body else {
        panic!("expected a block");
    };
    assert!(matches!(&body[0], Stmt::Switch { .. }));
}

#[test]
fn a_statement_that_starts_with_an_unknown_name_is_an_assignment() {
    // The bug this guards: an unknown name seen in type position used to be recorded
    // as a type, so a later `i=0;` read as a declaration and the rest of the file
    // fell over. `while (*buf=*st++)` is the TempleOS line that found it.
    let items = items(
        "U0 F(U8 *st)\n{\n  U8 buf[2];\n  while (*buf=*st++)\n    if (buf[0])\n      break;\n  i=0;\n}\n",
    );
    let Item::Function(f) = &items[0] else {
        panic!("expected a function");
    };
    let Some(Stmt::Block(body)) = &f.body else {
        panic!("expected a block");
    };
    assert!(matches!(&body[1], Stmt::While { .. }));
    assert!(matches!(&body[2], Stmt::Expr(Expr::Assign { .. })));
}

#[test]
fn a_broken_file_reports_an_error_instead_of_being_accepted() {
    // The point of the parser is to say no. `U0 F( {` cannot be a program.
    assert!(errors("U0 F( {\n}\n") > 0);
    assert!(errors("U0 F()\n{\n  x = ;\n}\n") > 0);
}
