//! Semantic tests. Each one is a contradiction the file itself proves, because the
//! checker is deliberately quiet about names that could come from a header.

use holycpp::ast::Program;
use holycpp::lexer::lex;
use holycpp::parser::parse;
use holycpp::sema::check;

fn program(src: &str) -> Program {
    let tokens = lex(src).expect("lex");
    let (program, errors) = parse(&tokens, src);
    assert!(errors.is_empty(), "parse errors: {:?}", errors);
    program
}

fn errors(src: &str) -> Vec<String> {
    let (_, errors) = check(&program(src));
    errors.into_iter().map(|e| e.message).collect()
}

#[test]
fn a_call_with_the_wrong_number_of_arguments_is_reported() {
    let e = errors("I64 Add(I64 a,I64 b)\n{\n  return a+b;\n}\nU0 F()\n{\n  Add(1);\n}\n");
    assert_eq!(e.len(), 1, "{:?}", e);
    assert!(
        e[0].contains("Add takes 2 to 2 arguments, 1 given"),
        "{:?}",
        e
    );
}

#[test]
fn a_default_parameter_makes_the_extra_argument_optional() {
    let e = errors(
        "U0 Say(U8 *fmt=NULL,I64 n=0)\n{\n}\nU0 F()\n{\n  Say(\"x\");\n  Say(\"x\",1);\n}\n",
    );
    assert!(e.is_empty(), "{:?}", e);
}

#[test]
fn a_varargs_function_takes_any_number_of_arguments() {
    // DocPrintPartial(doc,"%s",st) is real TempleOS code; without varargs in the
    // signature the checker called it an error.
    let e = errors("U0 Print(I64 doc,U8 *fmt,...)\n{\n}\nU0 F()\n{\n  Print(1,\"%s\",2);\n}\n");
    assert!(e.is_empty(), "{:?}", e);
}

#[test]
fn break_outside_a_loop_is_reported() {
    let e = errors("U0 F()\n{\n  break;\n}\n");
    assert_eq!(e.len(), 1, "{:?}", e);
    assert!(e[0].contains("break outside"), "{:?}", e);
}

#[test]
fn case_outside_a_switch_is_reported() {
    let e = errors("U0 F()\n{\n  case 1: break;\n}\n");
    assert!(e.iter().any(|m| m.contains("case outside")), "{:?}", e);
}

#[test]
fn a_field_a_class_does_not_have_is_reported() {
    let e = errors(
        "class CPoint\n{\n  I64 x;\n  I64 y;\n};\nU0 F(CPoint *p)\n{\n  p->x=1;\n  p->z=2;\n}\n",
    );
    assert_eq!(e.len(), 1, "{:?}", e);
    assert!(e[0].contains("no field z"), "{:?}", e);
}

#[test]
fn a_member_through_a_pointer_resolves() {
    let e = errors("class CPoint\n{\n  I64 x;\n};\nU0 F(CPoint *p)\n{\n  p->x=1;\n}\n");
    assert!(e.is_empty(), "{:?}", e);
}

#[test]
fn a_name_from_a_header_is_not_an_error() {
    // The whole corpus is fragments: #include brings names this compiler has not
    // read. Guessing that they are mistakes would make the checker useless.
    let e = errors("U0 F()\n{\n  SomeHeaderFunction(1,2,3);\n}\n");
    assert!(e.is_empty(), "{:?}", e);
}

#[test]
fn calling_a_global_as_a_function_is_reported() {
    let e = errors("I64 counter;\nU0 F()\n{\n  counter();\n}\n");
    assert_eq!(e.len(), 1, "{:?}", e);
    assert!(e[0].contains("not a function"), "{:?}", e);
}

#[test]
fn a_file_may_define_a_function_the_tree_already_has() {
    // Compiler/CMain.HC defines `U0 CInit()` while another program in the corpus
    // has a CInit with parameters. The file's own definition is the one that
    // counts; reporting a collision stopped the file before the backend saw it.
    let tokens = lex("U0 CInit(I64 a)\n{\n}\n").expect("lex");
    let (prelude, errors) = parse(&tokens, "");
    assert!(errors.is_empty(), "{:?}", errors);
    let tokens = lex("U0 CInit()\n{\n}\n").expect("lex");
    let (program, errors) = parse(&tokens, "");
    assert!(errors.is_empty(), "{:?}", errors);
    let (_, sema_errors) = holycpp::sema::check_with(&program, &[&prelude]);
    assert!(sema_errors.is_empty(), "{:?}", sema_errors);
}

#[test]
fn a_varargs_body_reads_argc_and_argv_as_declared_names() {
    // The two names a `...` function binds are not unresolved: counting them as
    // unknown would report every varargs function in the mirror.
    let (stats, errors) = check(&program(
        "U0 F(I64 a,...)\n{\n  I64 n=argc;\n  U8 *p=argv[0];\n}\n",
    ));
    assert!(errors.is_empty(), "{:?}", errors);
    assert_eq!(stats.unresolved_names, 0);
}

#[test]
fn a_plain_function_has_no_argc() {
    let (stats, _) = check(&program("U0 F(I64 a)\n{\n  I64 n=argc;\n}\n"));
    assert_eq!(stats.unresolved_names, 1);
}
