//! Backend tests. They check the shape of the emitted assembler and that the backend
//! refuses what it cannot do; the end-to-end proof (assemble, link, run, compare the
//! answer) is in the README, because it needs gcc and a linker.

use holycpp::ast::Program;
use holycpp::codegen::compile;
use holycpp::lexer::lex;
use holycpp::parser::parse;

fn program(src: &str) -> Program {
    let tokens = lex(src).expect("lex");
    let (program, errors) = parse(&tokens, src);
    assert!(errors.is_empty(), "parse errors: {:?}", errors);
    program
}

fn asm(src: &str) -> String {
    let (text, errors) = compile(&program(src));
    assert!(errors.is_empty(), "codegen errors: {:?}", errors);
    text
}

#[test]
fn a_function_gets_a_frame_and_a_return_label() {
    let a = asm("I64 Answer()\n{\n  return 42;\n}\n");
    assert!(a.contains(".globl Answer"), "{}", a);
    assert!(a.contains("Answer:"), "{}", a);
    assert!(a.contains("mov rax, 42"), "{}", a);
    assert!(a.contains(".Lret_Answer:"), "{}", a);
    assert!(a.contains("leave"), "{}", a);
    assert!(a.contains("ret"), "{}", a);
}

#[test]
fn parameters_arrive_in_the_system_v_registers() {
    let a = asm("I64 Add(I64 a,I64 b)\n{\n  return a+b;\n}\n");
    assert!(a.contains("mov [rbp-8], rdi"), "{}", a);
    assert!(a.contains("mov [rbp-16], rsi"), "{}", a);
    assert!(a.contains("add rax, rcx"), "{}", a);
}

#[test]
fn a_call_passes_its_arguments_in_registers() {
    let a = asm("I64 F(I64 x)\n{\n  return x;\n}\nI64 G()\n{\n  return F(7);\n}\n");
    assert!(a.contains("call F"), "{}", a);
    assert!(a.contains("pop rdi"), "{}", a);
}

#[test]
fn main_becomes_a_c_entry_point() {
    let a = asm("I64 Main()\n{\n  return 0;\n}\n");
    assert!(a.contains(".globl main"), "{}", a);
    assert!(a.contains("call Main"), "{}", a);
}

#[test]
fn a_while_loop_branches_back() {
    let a = asm("I64 F(I64 n)\n{\n  while (n>0)\n    n=n-1;\n  return n;\n}\n");
    assert!(a.contains(".Lwhile"), "{}", a);
    assert!(a.contains("jmp .Lwhile"), "{}", a);
}

#[test]
fn a_struct_field_is_an_offset_from_the_base() {
    // Layout: x at 0, y at 8, so `p->y` is a load eight bytes past the pointer.
    let a =
        asm("class CPoint\n{\n  I64 x;\n  I64 y;\n};\nI64 F(CPoint *p)\n{\n  return p->y;\n}\n");
    assert!(a.contains("add rax, 8"), "{}", a);
    assert!(a.contains("mov rax, [rax]"), "{}", a);
}

#[test]
fn a_switch_compares_against_one_stored_value() {
    let a = asm(
        "I64 F(I64 x)\n{\n  switch (x) {\n    case 1: return 1;\n    default: return 0;\n  }\n}\n",
    );
    assert!(a.contains("mov [rbp-"), "{}", a);
    assert!(a.contains("cmp rcx, rax"), "{}", a);
    assert!(a.contains(".Lcase"), "{}", a);
}

#[test]
fn break_leaves_the_innermost_loop() {
    let a = asm("I64 F(I64 n)\n{\n  while (n>0) {\n    break;\n  }\n  return n;\n}\n");
    assert!(a.contains("jmp .Lend"), "{}", a);
}

#[test]
fn an_unsupported_expression_is_refused_not_guessed() {
    let (_, errors) = compile(&program("I64 F()\n{\n  return 1.5;\n}\n"));
    assert!(!errors.is_empty(), "a float has no backend yet");
    assert!(
        errors[0].message.contains("not supported"),
        "{:?}",
        errors[0].message
    );
}

#[test]
fn a_string_becomes_an_address_in_read_only_data() {
    let a = asm("U8 *F()\n{\n  return \"hi\";\n}\n");
    assert!(a.contains("lea rax, [rip+.Lstr0]"), "{}", a);
    assert!(a.contains(".section .rodata"), "{}", a);
    assert!(a.contains(".byte 104"), "{}", a);
}

#[test]
fn sizeof_is_a_constant_and_an_array_index_scales_by_the_element() {
    let a = asm("I64 F(I64 i)\n{\n  I64 v[4];\n  v[1]=7;\n  return v[i]+sizeof(I64);\n}\n");
    assert!(a.contains("mov rax, 8"), "{}", a);
    assert!(a.contains("imul rax, rcx"), "{}", a);
}
