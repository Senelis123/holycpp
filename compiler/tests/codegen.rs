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

/// The text of the string literals a program emitted. The backend writes a literal
/// as its bytes in .rodata, so the format a program prints with is read back from
/// those bytes, not from the source.
fn rodata(a: &str) -> String {
    let mut out: Vec<u8> = Vec::new();
    for line in a.lines() {
        if let Some(rest) = line.trim().strip_prefix(".byte ") {
            if let Ok(b) = rest.trim().parse::<u8>() {
                out.push(b);
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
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
fn a_float_is_a_bit_pattern_and_a_cast_converts_it() {
    let a = asm("I64 F(F64 v)\n{\n  return (I64)(v*2.0);\n}\n");
    assert!(a.contains("movabs rax,"), "{}", a);
    assert!(a.contains("mulsd"), "{}", a);
    assert!(a.contains("cvttsd2si"), "{}", a);
}

#[test]
fn a_float_comparison_uses_the_vector_flags() {
    let a = asm("I64 F(F64 v)\n{\n  if (v>1.0) return 1;\n  return 0;\n}\n");
    assert!(a.contains("ucomisd"), "{}", a);
}

#[test]
fn a_print_statement_calls_the_host_printf() {
    // `"value %d\n",x;` is a statement in HolyC, not an expression someone forgot
    // to use. The bridge to the C library is the name printf and nothing more.
    let a = asm("I64 F()\n{\n  \"value %d\\n\",7;\n  return 0;\n}\n");
    assert!(a.contains("call printf"), "{}", a);
    assert!(a.contains("pop rdi"), "{}", a);
}

#[test]
fn an_unsupported_expression_is_refused_not_guessed() {
    let (_, errors) = compile(&program("I64 F()\n{\n  return sizeof(g());\n}\n"));
    assert!(!errors.is_empty(), "an unsupported form must be refused");
    assert!(
        errors[0].message.contains("cannot resolve") || errors[0].message.contains("not supported"),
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

#[test]
fn a_global_has_storage_and_is_addressed_through_rip() {
    // `gr.dc2->body = 5` needs an object behind the name. Before this, a global
    // was only a type the backend knew about, with no address.
    let src = "class CInner { I64 body; };\nclass CGr { CInner *dc2; };\nCInner inner;\nCGr gr;\nI64 Main()\n{\n  gr.dc2=&inner;\n  gr.dc2->body=5;\n  return gr.dc2->body;\n}\n";
    let asm = asm(src);
    assert!(asm.contains(".globl gr"), "{}", asm);
    assert!(asm.contains("gr:"), "{}", asm);
    assert!(asm.contains("[rip+inner]"), "{}", asm);
}

#[test]
fn the_segment_builtins_are_a_load_through_fs_and_gs() {
    // TempleOS keeps the running task behind the FS base and the CPU state behind
    // the GS base, so `Fs->x` is a load through fs:[0] plus the field offset.
    let a = asm("class CTask { I64 next; I64 flags; };\nI64 F()\n{\n  return Fs->flags;\n}\n");
    assert!(a.contains("mov rax, qword ptr fs:[0]"), "{}", a);
    assert!(a.contains("add rax, 8"), "{}", a);
    let b = asm("class CCPU { I64 tr; };\nI64 F()\n{\n  return Gs->tr;\n}\n");
    assert!(b.contains("mov rax, qword ptr gs:[0]"), "{}", b);
}

#[test]
fn a_segment_builtin_with_no_such_field_is_refused() {
    // The honest answer, not a silent read at offset zero.
    let (_, errors) = compile(&program(
        "class CTask { I64 next; };\nI64 F()\n{\n  return Fs->nope;\n}\n",
    ));
    assert!(!errors.is_empty());
}

#[test]
fn do_while_and_continue_compile() {
    // `continue` in a `do` body jumps to the condition, in a `for` body to the step.
    let a = asm("I64 F(I64 n)\n{\n  I64 i=0,t=0;\n  do {\n    i++;\n    if (i==3) continue;\n    t=t+i;\n  } while (i<n);\n  return t;\n}\n");
    assert!(a.contains(".Ldo"), "{}", a);
    assert!(a.contains(".Lstep"), "{}", a);
}

#[test]
fn a_field_of_a_class_name_is_its_offset() {
    // `CSprite *p = elems - offset(CSprite.start);` is how TempleOS walks a list:
    // the field of a class name is the number of bytes to the field, not a value.
    let a = asm("class C { I64 a; I64 b; };\nI64 F()\n{\n  return C.b + offset(C.a);\n}\n");
    assert!(a.contains("mov rax, 8"), "{}", a);
    assert!(a.contains("mov rax, 0"), "{}", a);
    assert!(!a.contains("call offset"), "{}", a);
}

#[test]
fn fields_of_an_anonymous_union_share_one_offset() {
    // `class U { union { I64 a; U8 b[8]; }; };` puts a and b at the same address.
    // Laying them out one after another compiles and reads the wrong bytes.
    let a = asm("class U { union { I64 a; U8 b[8]; }; };\nI64 F()\n{\n  U u;\n  u.a=258;\n  return u.b[0]+u.b[1]*256;\n}\n");
    // A field offset would show up as `add rax, 8` and the like; both members of
    // the union sit at zero, so no such line may appear.
    let offsets: Vec<&str> = a
        .lines()
        .filter(|l| {
            let t = l.trim_start();
            match t.strip_prefix("add rax, ") {
                Some(rest) => rest.chars().all(|c| c.is_ascii_digit()),
                None => false,
            }
        })
        .collect();
    assert!(
        offsets.is_empty(),
        "no field should need an offset: {:?}",
        offsets
    );
}

#[test]
fn a_class_named_in_capitals_still_declares_a_variable() {
    // `UU u;` used to read as an assembly mnemonic followed by a register, so the
    // declaration vanished. TempleOS names classes CD, CGDT, CCPU.
    let a = asm("class CD { I64 days; };\nI64 F()\n{\n  CD d;\n  d.days=7;\n  return d.days;\n}\n");
    assert!(a.contains("mov qword ptr [rbp-8], 0"), "{}", a);
}

#[test]
fn a_class_that_declares_its_instance_keeps_the_class() {
    // TempleOS writes `public class CGrGlbls { ... } gr;`, a class and its single
    // instance in one statement. Keeping only `gr` left every field read through
    // it without a layout.
    let a = asm("class C { I64 a; I64 b; } one;\nI64 F()\n{\n  one.b=7;\n  return one.b;\n}\n");
    // The class must be laid out: b sits at offset 8 and the instance is 16 bytes.
    assert!(a.contains("add rax, 8"), "{}", a);
    assert!(a.contains(".zero 16"), "{}", a);
}

#[test]
fn a_comma_expression_runs_each_part_and_keeps_the_last() {
    // `(a=3,a+4)` assigns then adds: the value is the last expression, and the
    // assignment still happens. Refusing it cost 269 constructs in TempleOS.
    let a = asm("I64 F()\n{\n  I64 a;\n  return (a=3,a+4);\n}\n");
    assert!(a.contains("mov rax, 3"), "{}", a);
    assert!(a.contains("mov rax, 4"), "{}", a);
    assert!(a.contains("add rax, rcx"), "{}", a);
}

#[test]
fn adjacent_string_literals_become_one_string() {
    // HolyC writes long messages as `"A" "B"`, and the parts join at compile time.
    // Strings are emitted as bytes, so the joined text is 65 66 67 68 (ABCD).
    let a = asm("I64 Main()\n{\n  \"<%s>\\n\",\"AB\" \"CD\";\n  return 0;\n}\n");
    let abcd = "  .byte 65\n  .byte 66\n  .byte 67\n  .byte 68\n";
    assert!(a.contains(abcd), "{}", a);
}

#[test]
fn a_function_pointer_call_goes_through_the_register() {
    // `fp=&F; fp(3)` is a call through a variable: the address is kept on the stack
    // while the arguments are evaluated, then called through r11.
    let a = asm("I64 F(I64 x)\n{\n  return x+x;\n}\nI64 Main()\n{\n  I64 (*fp)(I64 x);\n  fp=&F;\n  return fp(21);\n}\n");
    assert!(a.contains("lea rax, [rip+F]"), "{}", a);
    assert!(a.contains("call r11"), "{}", a);
    assert!(!a.contains("call fp"), "{}", a);
}

#[test]
fn a_prefix_increment_produces_the_new_value() {
    // `++x` steps the operand and its value is the stepped one, unlike `x++`.
    let a = asm("I64 Main()\n{\n  I64 a=5,b;\n  b=++a;\n  return a+b;\n}\n");
    assert!(a.contains("add rax, 1"), "{}", a);
    assert!(a.contains("mov [rcx], rax"), "{}", a);
}

#[test]
fn a_function_name_in_a_value_position_is_its_address() {
    // HolyC fills a callback with a bare name: `draw_it=DrawIt;`. Without the
    // address the name is unknown, which was the largest refusal in TempleOS.
    let a = asm(
        "I64 F()\n{\n  return 1;\n}\nI64 Main()\n{\n  I64 (*fp)(I64 x);\n  fp=F;\n  return 0;\n}\n",
    );
    assert!(a.contains("lea rax, [rip+F]"), "{}", a);
}

#[test]
fn sizeof_of_a_type_name_uses_the_layout() {
    // `sizeof(CD3I32)` names a type with no value to take the type of; the class is
    // laid out, so the size is known.
    let a = asm("class C { I64 a; I64 b; U8 c; };\nI64 Main()\n{\n  return sizeof(C);\n}\n");
    assert!(a.contains("mov rax, 24"), "{}", a);
}

#[test]
fn two_floats_combine_with_a_truth_test() {
    // `f && g` on floats is a truth test, not a bit operation: each side is compared
    // with zero, and the right side only runs when the left one is true.
    let a = asm("I64 Main()\n{\n  F64 a=1.5,b=0.0;\n  if (a && b) return 1;\n  return 0;\n}\n");
    assert!(a.contains("ucomisd"), "{}", a);
    assert!(a.contains("je .Lshort"), "{}", a);
}

#[test]
fn a_dolldoc_command_in_value_position_is_text() {
    // `$...$` is documentation that sits in the source; refusing it stopped 36
    // files from compiling.
    let a = asm("U8 *S()\n{\n  return $LK,\"x\"$;\n}\n");
    assert!(a.contains(".Lstr"), "{}", a);
}

#[test]
fn a_shift_on_a_float_value_uses_its_bits() {
    // TempleOS shifts values it declared F64; the shift is on the 64-bit pattern.
    let a = asm("I64 Main()\n{\n  F64 c=4.0;\n  return c<<2;\n}\n");
    assert!(a.contains("shl rax, cl"), "{}", a);
}

#[test]
fn an_array_of_pointers_keeps_its_pointer_level() {
    // `C *t[3]` has elements of type `C *`, so `t[0]->field` must work. Dropping
    // the pointer level on indexing refused 101 uses.
    let a = asm("class C { I64 a; };\nI64 Main()\n{\n  C x;\n  C *t[3];\n  t[0]=&x;\n  t[0]->a=5;\n  return t[0]->a;\n}\n");
    assert!(a.contains("add rax, 0") || a.contains("mov"), "{}", a);
}

#[test]
fn a_bare_instruction_is_a_statement() {
    // HolyC writes `PUSHFD` / `POPFD` as statements around a critical section. The
    // 32-bit mnemonics mean pushfq/popfq in 64-bit code.
    let a = asm("I64 Main()\n{\n  I64 a;\n  PUSHFD\n  a=5;\n  POPFD\n  return a;\n}\n");
    assert!(a.contains("pushfq"), "{}", a);
    assert!(a.contains("popfq"), "{}", a);
}

#[test]
fn a_case_range_tests_both_ends() {
    // `case 1...9:` is one arm for a whole range. Reading it as `case 1:` compiles
    // and silently matches only the low value.
    let a = asm("I64 T(I64 v)\n{\n  I64 r;\n  switch (v) {\n  case 1...9:\n    r=7;\n    break;\n  default:\n    r=1;\n    break;\n  }\n  return r;\n}\n");
    assert!(a.contains("jbe .Lcase"), "{}", a);
}

#[test]
fn a_local_type_does_not_leak_into_the_next_function() {
    // `c` is F64 in the first function and a class instance in the second. Keeping
    // the type table across functions made `c[0].p` ask an F64 for a field.
    let a = asm("class C { F64 p; };\nI64 F()\n{\n  F64 c=1.0;\n  return 0;\n}\nI64 G()\n{\n  C c[2];\n  c[0].p=2.0;\n  return 0;\n}\n");
    assert!(a.contains("add rax, 0") || a.contains("mov"), "{}", a);
}

#[test]
fn a_label_before_a_case_is_still_a_case() {
    // TempleOS writes `start:` then `case 'π':`. The switch must treat the pair as
    // one arm, not let the case fall through to the statement emitter.
    let a = asm("I64 Main()\n{\n  I64 v=5,r=0;\n  switch (v) {\n  again:\n  case 5:\n    r=7;\n    break;\n  default:\n    r=9;\n  }\n  return r;\n}\n");
    assert!(a.contains("_again:"), "{}", a);
    assert!(a.contains(".Lcase"), "{}", a);
}

#[test]
fn a_float_remainder_is_real_arithmetic() {
    // `π%(2*π)` is a remainder, not a bit operation: x - trunc(x/y)*y.
    let a = asm("I64 Main()\n{\n  F64 a=7.5,b=2.0;\n  return a%b;\n}\n");
    assert!(a.contains("cvttsd2si"), "{}", a);
    assert!(a.contains("divsd"), "{}", a);
}

#[test]
fn a_field_after_an_anonymous_union_keeps_its_offset() {
    // `class CMemberLst { union { I64 a; I64 b; } CHashFun *fun_ptr; };` lost the
    // field that follows the union, which made the class one field short and put
    // every later offset in the wrong place.
    let a = asm(
        "class Bar\n{\n  I64 a;\n  union {\n    I64 x;\n    I64 y;\n  }\n  Baz *fun_ptr;\n};\nclass Baz { I64 n; };\nI64 Main()\n{\n  Bar b;\n  Baz z;\n  b.fun_ptr = &z;\n  return 8;\n}\n",
    );
    assert!(
        a.contains("add rax, 16"),
        "the field after the union is not at 16:\n{}",
        a
    );
}

#[test]
fn a_memory_attribute_in_front_of_a_type_is_not_the_type() {
    // `public _extern SYS_CPU_STRUCTS CCPU *cpu_structs;` declares a CCPU pointer;
    // reading SYS_CPU_STRUCTS as the type made every field of CCPU unknown.
    let a = asm(
        "class CCPU\n{\n  I64 num;\n};\n_extern SYS_CPU_STRUCTS CCPU *cpu_structs;\nI64 Main()\n{\n  CCPU *c;\n  c = cpu_structs;\n  return 9;\n}\n",
    );
    assert!(a.contains(".globl cpu_structs"), "{}", a);
}

#[test]
fn a_function_pointer_parameter_can_be_called() {
    // The name inside `I64 (*op)(I64 a,I64 b)` is the parameter's name; dropping
    // it made every call through it an unknown name.
    let a = asm(
        "I64 Add(I64 x,I64 y)\n{\n  return x+y;\n}\nI64 Apply(I64 (*op)(I64 a,I64 b),I64 a,I64 b)\n{\n  return op(a,b);\n}\n",
    );
    assert!(
        a.contains("call r"),
        "the call through the parameter is not indirect:\n{}",
        a
    );
}

#[test]
fn a_global_named_after_a_register_is_renamed() {
    // `dx` is a global in `Demo/Graphics/Bounce.HC` and the name of a register too, so
    // `lea rax, [rip+dx]` is not an address the assembler accepts. Twelve files that
    // counted as compiled produced text gcc refused.
    let a = asm("I64 dx;\n\nU0 Set()\n{\n  dx = 1;\n}\n");
    assert!(a.contains("hc_dx:"), "{}", a);
    assert!(a.contains("[rip+hc_dx]"), "{}", a);
    assert!(!a.contains("[rip+dx]"), "{}", a);
}

#[test]
fn a_label_written_twice_gets_two_assembler_labels() {
    // `Compiler/PrsExp.HC` writes `start:` twice inside one switch. Two symbols with
    // one name is not assembler, so each definition gets its own number.
    let a = asm("U0 F(I64 n)\n{\n  start:\n  if (n) goto start;\n  start:\n  return;\n}\n");
    let starts: Vec<&str> = a
        .lines()
        .filter(|l| l.trim_start().starts_with(".Luser") && l.ends_with(':'))
        .collect();
    assert_eq!(starts.len(), 2, "{}", a);
    assert_ne!(starts[0], starts[1], "{}", a);
}

#[test]
fn a_bare_case_takes_one_more_than_the_case_before_it() {
    // `Demo/NullCase.HC`: `case:` means "the previous case plus one", starting at
    // zero, and it is not the default arm. Reading it as `default` gave four arms of
    // one switch the same label, which is silently wrong code.
    let a = asm(
        "U0 F(I64 i)\n{\n  switch (i) {\n    case: \"zero\"; break;\n    case: \"one\"; break;\n    case 10: \"ten\"; break;\n    case: \"eleven\"; break;\n  }\n}\n",
    );
    for value in ["0", "1", "10", "11"] {
        assert!(
            a.contains(&format!("mov rax, {}\n", value)),
            "case {} missing from:\n{}",
            value,
            a
        );
    }
}

#[test]
fn a_bare_instruction_does_not_swallow_the_next_statement() {
    // `Kernel/MultiProc.HC` writes `WBINVD` alone on a line, with a comment after it
    // and no semicolon, and then a `*(...)` statement on the next line. Reading the
    // name as a value made the `*` of the next line a multiplication and the whole
    // file was refused.
    let a = asm("U0 F(U64 *p)\n{\n  WBINVD //not sure why this is needed\n  *p=1;\n}\n");
    assert!(a.contains("  wbinvd\n"), "{}", a);
    // The dereference stores through the pointer it just loaded.
    assert!(a.contains("mov rax, [rbp-8]"), "{}", a);
    assert!(a.contains("mov [rcx], rax"), "{}", a);
    assert!(
        !a.contains("imul"),
        "the `*` must not be read as a multiplication:\n{}",
        a
    );
}

#[test]
fn the_address_of_a_constant_is_refused_and_named() {
    // `SpriteSideBar.HC` writes `Bt(&tmpg->type,&SPf_SEL)` with `#define SPf_SEL 7`,
    // and the statement right after it passes `SPf_SEL` with no `&`. A temporary's
    // address is not what was meant, so the refusal says what is wrong.
    let (_, errors) = compile(&program("I64 Bt(U8 *field,I64 bit);\n\nI64 F(I64 *p)\n{\n  return Bt((U8 *)p,&7);\n}\n"));
    assert!(!errors.is_empty(), "the address of a constant must be refused");
    assert!(
        errors[0].message.contains("address of a constant"),
        "{}",
        errors[0].message
    );
}

#[test]
fn a_class_by_value_takes_two_registers() {
    // A class of nine to sixteen bytes goes in two argument registers, which is what
    // the C ABI does. Passing the first word only made `Sum(q)` return 180 for 42,
    // because the callee read the second half out of the saved frame pointer.
    let a = asm("class Pair { I64 a; I64 b; };\n\nI64 Sum(Pair p)\n{\n  return p.a+p.b;\n}\n\nI64 F(Pair q)\n{\n  return Sum(q);\n}\n");
    // The callee writes both incoming registers into its slot.
    assert!(a.contains("mov [rbp-16], rdi"), "{}", a);
    assert!(a.contains("mov [rbp-8], rsi"), "{}", a);
    // The caller pushes both words of the class it was given.
    assert!(a.contains("push qword ptr [rax]"), "{}", a);
    assert!(a.contains("push qword ptr [rax+8]"), "{}", a);
}

#[test]
fn a_local_array_of_a_class_gets_its_whole_size() {
    // `Item a[4]` is four Items. A class name was taken as the size on its own, so the
    // array got eight bytes of stack and wrote over the saved frame pointer - a
    // segfault in the demo, and a wrong answer in anything smaller.
    let a = asm("class Item { I64 v; };\n\nI64 F()\n{\n  Item a[4];\n  I64 i;\n  i=0;\n  a[i].v=1;\n  return a[i].v;\n}\n");
    // The frame has to hold the array (32 bytes) plus the loop variable.
    let frame: i64 = a
        .lines()
        .find_map(|l| l.trim().strip_prefix("sub rsp, "))
        .and_then(|n| n.parse().ok())
        .unwrap_or(0);
    assert!(frame >= 40, "frame {} is too small for Item a[4]:\n{}", frame, a);
}

#[test]
fn a_pointer_sum_moves_whole_elements() {
    // `p+2` on an `Item *` moves two Items. Scaling by one byte read the wrong element
    // and returned a plausible number.
    let a = asm("class Item { I64 v; };\n\nI64 F(Item *p)\n{\n  return (p+2)->v;\n}\n");
    assert!(a.contains("imul rcx, 8"), "{}", a);
}

#[test]
fn a_class_comes_back_in_two_registers() {
    // A function returning a class of nine to sixteen bytes returns its words in
    // rax:rdx. Returning the address left `q=Make(20,22)` with 20 in `q.a` and nothing
    // in `q.b` - a wrong answer, not a refusal.
    let a = asm("class Pair { I64 a; I64 b; };\n\nPair Make(I64 a,I64 b)\n{\n  Pair p;\n  p.a=a;\n  p.b=b;\n  return p;\n}\n\nI64 F()\n{\n  Pair q;\n  q=Make(20,22);\n  return q.a+q.b;\n}\n");
    assert!(a.contains("mov rdx, [rax+8]"), "the second word must come back in rdx:\n{}", a);
    assert!(a.contains("mov [rcx+8], rdx"), "the caller must store the second word:\n{}", a);
}

#[test]
fn an_indirect_call_passes_a_class_in_two_registers() {
    // `f(q)` through a function pointer handed over one word and returned 204 for 42.
    let a = asm("class Pair { I64 a; I64 b; };\n\nI64 Add(Pair p)\n{\n  return p.a+p.b;\n}\n\nI64 F()\n{\n  I64 (*f)(Pair);\n  Pair q;\n  q.a=20;\n  q.b=22;\n  f=&Add;\n  return f(q);\n}\n");
    assert!(a.contains("call r11"), "{}", a);
    assert!(a.contains("push qword ptr [rax+8]"), "{}", a);
}

#[test]
fn a_pointer_difference_counts_elements() {
    // `q-p` on two `Item *` is a count of Items: 24 bytes is 3 elements, not 24.
    let a = asm("class Item { I64 v; };\n\nI64 F(Item *p,Item *q)\n{\n  return ToI64(q-p);\n}\n");
    assert!(a.contains("sub rax, rcx"), "{}", a);
    assert!(a.contains("idiv rcx"), "{}", a);
}

#[test]
fn a_pointer_steps_by_what_it_points_at() {
    // `s++` on a `U8 *` moves one byte and the pointer keeps all eight bytes of its
    // slot. Stepping by eight walked off the end of every string, and storing the step
    // width truncated the pointer to a byte.
    let a = asm("I64 F()\n{\n  U8 *s;\n  I64 n;\n  s=\"hi\";\n  n=0;\n  while (*s) {\n    n++;\n    s++;\n  }\n  return n;\n}\n");
    assert!(a.contains("movzx rax, byte ptr [rax]"), "{}", a);
    assert!(a.contains("lea rdx, [rax+1]"), "{}", a);
    assert!(a.contains("mov [rcx], rdx"), "{}", a);
}

#[test]
fn an_array_initialiser_fills_every_element() {
    // `I64 a[3]=1,2,3;` is three elements. Read as one comma expression it stored the
    // last value in the first element and left the rest zero.
    let a = asm("I64 F()\n{\n  I64 a[3]=1,2,3;\n  return a[0]+a[1]+a[2];\n}\n");
    // Three stores, eight bytes apart, and no element left zero.
    let stores: Vec<&str> = a
        .lines()
        .map(str::trim)
        .filter(|l| l.starts_with("mov [rbp-") && l.ends_with("], rax"))
        .collect();
    assert_eq!(stores.len(), 3, "one store per element:\n{}", a);
    for value in ["mov rax, 1", "mov rax, 2", "mov rax, 3"] {
        assert!(a.contains(value), "{} missing from:\n{}", value, a);
    }
}

#[test]
fn a_global_initialiser_is_data_and_not_zeros() {
    let a = asm("class P { I64 x,y; };\nP g[3]={1,2,3,4,5,6};\nI64 main(){ return g[0].x; }\n");
    for v in ["1", "2", "3", "4", "5", "6"] {
        assert!(a.contains(&format!("  .quad {}\n", v)), "{}", a);
    }
    assert!(!a.contains(".zero 48"), "{}", a);
}

#[test]
fn a_global_initialiser_that_is_not_data_runs_when_the_file_loads() {
    // `I64 m=n;` reads another global, so it is not data. HolyC runs it when the file
    // is loaded: the storage starts as zeros and `__toplevel` makes the assignment,
    // which is why this is not a refusal and not a silent zero either.
    let a = asm("I64 n=5;\nI64 m=n;\nI64 main(){ return m; }\n");
    assert!(a.contains(".globl __toplevel"), "{}", a);
    assert!(a.contains("call __toplevel"), "{}", a);
    assert!(a.contains("mov rax, [rip+n]"), "{}", a);
}

#[test]
fn a_global_pointer_is_a_load_and_not_an_address() {
    let a = asm("I64 g=5;\nI64 *pg=&g;\nI64 main(){ return *pg; }\n");
    assert!(a.contains(".quad g"), "{}", a);
    assert!(a.contains("mov rax, [rip+pg]"), "{}", a);
}

#[test]
fn an_array_of_pointers_steps_one_pointer() {
    let a = asm("U8 *names[3]={\"one\",\"two\"};\nI64 main(){ return names[1][0]; }\n");
    assert!(a.contains(".quad .Lstr0"), "{}", a);
    assert!(a.contains("mov rcx, 8"), "{}", a);
}

#[test]
fn an_array_argument_passes_its_address() {
    let a = asm("class P{I64 x,y;};\nP t[2];\nI64 Sum(P *p,I64 n){ return p[0].x; }\nI64 main(){ return Sum(t,2); }\n");
    assert!(a.contains("lea rax, [rip+t]"), "{}", a);
    assert!(!a.contains("push qword ptr [rax+8]"), "{}", a);
}

#[test]
fn an_array_of_pointers_takes_a_slot_per_element() {
    let a = asm("class P{I64 x,y;};\nI64 main(){ P *arr[2]; arr[0]=0; return 0; }\n");
    assert!(a.contains("sub rsp, 16"), "{}", a);
}

#[test]
fn a_local_brace_initialiser_is_stored() {
    let a = asm("I64 main(){ I64 a[3]={1,2,3}; return a[0]; }\n");
    // A wide immediate goes through a register: `mov qword ptr [mem], imm64` is not
    // an instruction, and the assembler refused a float array initialiser over it.
    assert!(a.contains("movabs rax, 1"), "{}", a);
    assert!(a.contains("movabs rax, 3"), "{}", a);
    assert!(!a.contains("mov qword ptr [rbp"), "{}", a);
}

#[test]
fn sizeof_a_pointer_is_eight_bytes() {
    let a = asm("class P{I64 x,y;};\nI64 main(){ P a; P *p=&a; return sizeof(p); }\n");
    assert!(a.contains("mov rax, 8"), "{}", a);
    assert!(!a.contains("mov rax, 16"), "{}", a);
}

#[test]
fn a_two_word_class_copy_reads_both_words() {
    let a = asm("class P{I64 x,y;};\nI64 main(){ P a; P b; a.x=1; a.y=2; b=a; return b.x; }\n");
    assert!(a.contains("mov rdx, [rax+8]"), "{}", a);
    assert!(a.contains("mov [rcx+8], rdx"), "{}", a);
}

#[test]
fn a_string_into_a_byte_array_is_bytes() {
    let a = asm("I64 main(){ U8 s[4]=\"abc\"; return s[2]; }\n");
    assert!(a.contains("mov byte ptr [rbp"), "{}", a);
    assert!(!a.contains("mov [rbp"), "{}", a);
}

#[test]
fn an_array_name_steps_one_element() {
    let a = asm("class P{I64 x,y;};\nP t[2];\nI64 main(){ P *q=t+1; q->x=1; return t[1].x; }\n");
    assert!(a.contains("mov rcx, 16"), "{}", a);
}

#[test]
fn a_two_dimension_array_of_pointers_indexes_by_address() {
    let a = asm("class P{I64 x,y;};\nI64 main(){ P *grid[2][2]; grid[1][1]=0; return 0; }\n");
    assert!(a.contains("mov rcx, 16"), "{}", a);
    assert!(a.contains("mov rcx, 8"), "{}", a);
}

#[test]
fn an_integer_next_to_a_float_is_converted() {
    let a = asm("I64 main(){ F64 y=2.0; return (I64)(y*12); }\n");
    assert!(a.contains("cvtsi2sd"), "{}", a);
}

#[test]
fn a_float_assigned_to_an_integer_is_converted() {
    let a = asm("I64 main(){ F64 x=3.5; I64 i=x; return i; }\n");
    assert!(a.contains("cvttsd2si"), "{}", a);
}

#[test]
fn a_conditional_leaves_one_of_two_values() {
    let a = asm("I64 main(){ I64 k=1; return k ? 42 : 0; }\n");
    assert!(a.contains("test rax, rax"), "{}", a);
    assert!(a.contains("je .Lelse"), "{}", a);
    assert!(a.contains(".Lend"), "{}", a);
}

#[test]
fn a_name_the_assembler_reads_as_an_operator_is_renamed() {
    let a = asm("I64 Eq(I64 a,I64 b){ return a-b; }\nI64 main(){ return Eq(2,1); }\n");
    assert!(a.contains("hc_Eq"), "{}", a);
}

#[test]
fn sizeof_an_array_of_classes_is_the_whole_array() {
    let a = asm("class P{I64 x,y;};\nI64 main(){ P t[3]; return (I64)sizeof(t); }\n");
    assert!(a.contains("mov rax, 48"), "{}", a);
}

#[test]
fn a_32_bit_sum_wraps_at_32_bits() {
    let a = asm("I64 main(){ U32 a=1; U32 b=2; return a+b; }\n");
    assert!(a.contains("mov eax, eax"), "{}", a);
    let b = asm("I64 main(){ I32 a=1; I32 b=2; return a+b; }\n");
    assert!(b.contains("movsxd rax, eax"), "{}", b);
}

#[test]
fn an_array_of_function_pointers_declares_and_calls() {
    let a = asm("I64 Add(I64 a,I64 b){ return a+b; }\nI64 main(){ I64 (*t[2])(I64,I64); t[0]=Add; return t[0](1,2); }\n");
    assert!(a.contains("call r11"), "{}", a);
}

#[test]
fn a_u32_load_is_zero_extended() {
    let a = asm("class W{ U32 v; };\nI64 main(){ W w; w.v=1; return w.v; }\n");
    assert!(a.contains("mov eax, dword ptr [rax]"), "{}", a);
    assert!(!a.contains("movsxd rax, dword ptr [rax]"), "{}", a);
}

#[test]
fn a_parenthesised_name_stays_a_multiplication() {
    let a = asm("I64 main(){ I64 i=3; return (i)*2; }\n");
    assert!(a.contains("imul rax, rcx"), "{}", a);
}

#[test]
fn a_cast_to_a_class_pointer_parses() {
    let a = asm("class A{I64 v;};\nI64 main(){ A b; A *p=(A *)&b; return p->v; }\n");
    assert!(a.contains("add rax, 0") || a.contains("mov rax, [rax]"), "{}", a);
}

#[test]
fn an_indirect_call_returns_a_big_class_through_memory() {
    let a = asm("class Big{I64 a,b,c;};\nBig Make(I64 x){ Big r; r.a=x; return r; }\nI64 main(){ Big t[2]; Big (*f)(I64)=Make; t[1]=f(7); return t[1].a; }\n");
    assert!(a.contains("call r11"), "{}", a);
}

#[test]
fn a_compound_step_on_a_pointer_scales_by_the_element() {
    let a = asm("I64 main(){ I64 a[3]={1,2,3}; I64 *p=&a[0]; p+=2; return *p; }\n");
    assert!(a.contains("imul rcx, 8"), "{}", a);
}

#[test]
fn an_unsigned_divide_does_not_extend_the_sign() {
    let a = asm("I64 f(U64 a)\n{\n  return a/3;\n}\n");
    assert!(a.contains("div rcx"), "{}", a);
    assert!(!a.contains("idiv"), "{}", a);
}

#[test]
fn a_pointer_difference_is_a_count_and_is_not_scaled_again() {
    let a = asm("I64 f(I64 *p, I64 *q)\n{\n  return (p-q)+2;\n}\n");
    assert!(a.contains("idiv rcx"), "{}", a);
    assert!(!a.contains("imul"), "{}", a);
}

#[test]
fn and_skips_the_right_side_when_the_left_one_decides() {
    let a = asm("I64 f(I64 n)\n{\n  if (0 && (n=5))\n    n=9;\n  return n;\n}\n");
    assert!(a.contains("je .Lshort"), "{}", a);
    assert!(a.contains(".Lshort"), "{}", a);
}

#[test]
fn or_skips_the_right_side_when_the_left_one_decides() {
    let a = asm("I64 f(I64 n)\n{\n  if (1 || (n=5))\n    n=9;\n  return n;\n}\n");
    assert!(a.contains("jne .Lshort"), "{}", a);
}

#[test]
fn a_float_compound_step_uses_float_arithmetic() {
    let a = asm("I64 f()\n{\n  F64 s=0.0;\n  s+=0.5;\n  return 0;\n}\n");
    assert!(a.contains("addsd xmm0, xmm1"), "{}", a);
}

#[test]
fn a_pointer_global_holds_the_address_of_its_string() {
    let a = asm("U8 *S=\"a string longer than eight\";\nI64 Main()\n{\n  return S[0];\n}\n");
    assert!(a.contains(".quad .Lstr"), "{}", a);
}

#[test]
fn an_array_member_decays_to_its_address() {
    // `I64 *p=s.v;` takes the array's address; loading its first word instead made a
    // call that was handed `s.v` read a number as a pointer.
    let a = asm("class S { I64 v[3]; };\nI64 Main()\n{\n  S s;\n  I64 *p=s.v;\n  return 0;\n}\n");
    assert!(a.contains("lea rax, [rbp-24]"), "{}", a);
}

#[test]
fn a_two_word_class_from_a_call_fills_the_whole_slot() {
    let a = asm(
        "class S { I64 v[2]; };\nS Make(I64 a)\n{\n  S s;\n  s.v[0]=a;\n  s.v[1]=2;\n  return s;\n}\nI64 Main()\n{\n  S t=Make(40);\n  return 0;\n}\n",
    );
    assert!(a.contains("mov [rbp-8], rdx"), "{}", a);
}

#[test]
fn an_unsized_byte_array_takes_its_length_from_the_text() {
    let a = asm("I64 Main()\n{\n  U8 s[]=\"hi there\";\n  return s[0];\n}\n");
    assert!(a.contains("[rbp-8], 0"), "{}", a);
}

#[test]
fn an_array_plus_one_is_a_pointer_to_an_element() {
    // `(t+1)->v` was refused because the sum kept the array's type; the step is
    // scaled by the element, and the arrow needs a pointer.
    let a = asm("class S { I64 v; };\nI64 Main()\n{\n  S t[3];\n  (t+1)->v=40;\n  return 0;\n}\n");
    assert!(a.contains("imul rcx, 8"), "{}", a);
    assert!(a.contains("mov [rcx], rax"), "{}", a);
}

#[test]
fn a_narrow_local_is_read_at_its_own_width() {
    let a = asm("I64 Main()\n{\n  I32 i=2147483647;\n  i=i+1;\n  return 0;\n}\n");
    assert!(a.contains("movsxd rax, dword ptr [rbp"), "{}", a);
    assert!(a.contains("mov dword ptr [rbp"), "{}", a);
}

#[test]
fn a_signed_two_byte_field_is_read_with_a_sign_extension() {
    let a = asm("class S { I16 h; };\nI64 Main()\n{\n  S s;\n  return (s.h<0);\n}\n");
    assert!(a.contains("movsx rax, word ptr [rax]"), "{}", a);
}

#[test]
fn a_narrow_return_value_is_cut_to_its_width() {
    let a = asm("U8 Narrow()\n{\n  return -1;\n}\n");
    assert!(a.contains("movzx eax, al"), "{}", a);
}

#[test]
fn a_local_class_can_start_from_braces() {
    // Refused outright before: the values are the ones the global emitter folds.
    let a = asm("class S { I64 a,b; };\nI64 Main()\n{\n  S s={40,2};\n  return s.a;\n}\n");
    assert!(a.contains("movabs rax, 40"), "{}", a);
    assert!(a.contains("movabs rax, 2"), "{}", a);
}

#[test]
fn an_array_parameter_is_a_pointer() {
    // `I64 Sum(I64 a[3])` could not be parsed at all before; the parameter is a
    // pointer to the element, and the dimensions are dropped.
    let a = asm("I64 Sum(I64 a[3])\n{\n  return a[0];\n}\n");
    assert!(a.contains("Sum:"), "{}", a);
    let b = asm("I64 Fill(U8 s[])\n{\n  return s[0];\n}\n");
    assert!(b.contains("Fill:"), "{}", b);
}

#[test]
fn a_table_of_text_starts_each_row() {
    // Folding a string as a value refused the whole initialiser.
    let a = asm("U8 Names[2][4]=\"ab\",\"cd\";\nI64 Main()\n{\n  return Names[1][0];\n}\n");
    assert!(a.contains(".byte 99"), "{}", a);
}

#[test]
fn a_row_of_text_and_numbers_starts_at_its_own_row() {
    // The values arrive flattened; a row's worth of fields is one record.
    let a = asm("class S { U8 n[4]; I64 k; };\nS g[2]={{\"ab\",1},{\"cd\",2}};\nI64 Main()\n{\n  return g[1].k;\n}\n");
    assert!(a.contains(".byte 99"), "{}", a);
    assert!(a.contains(".quad 2"), "{}", a);
}

/// What the compiler says when it refuses a program: the parse errors if it cannot be
/// parsed, the backend errors otherwise. Empty means it was accepted.
fn refusals(src: &str) -> String {
    let tokens = lex(src).expect("lex");
    let (program, errors) = parse(&tokens, src);
    if !errors.is_empty() {
        return errors
            .iter()
            .map(|e| e.message.clone())
            .collect::<Vec<_>>()
            .join("; ");
    }
    let (_text, errors) = compile(&program);
    errors
        .iter()
        .map(|e| e.message.clone())
        .collect::<Vec<_>>()
        .join("; ")
}

#[test]
fn the_known_gaps_are_refused_and_not_answered_wrong() {
    // A pointer to an array used to be one of these gaps - a plain `I64 *p[2]`
    // reading of it would index with the wrong stride - and is now a pointer whose
    // pointee is a row. The test stays so a regression puts it back under this name.
    assert!(refusals("I64 Main()\n{\n  I64 t[2];\n  I64 (*p)[2];\n  p=&t;\n  return (*p)[1];\n}\n").is_empty());
    // An anonymous struct inside a union.
    assert!(!refusals("union U { I64 w; struct { I64 lo,hi; } s; };\nI64 Main()\n{\n  return 0;\n}\n").is_empty());
    // A parameter of more than one dimension used to be refused by name; it now
    // decays to a pointer whose pointee is a row. The test stays so a regression
    // puts it back under the same name.
    assert!(refusals("I64 F(I64 m[2][3])\n{\n  return m[1][2];\n}\n").is_empty());
    // A typedef name is a type: `sizeof(MyInt)` and a field of a typedef'd class
    // used to be refused by the backend.
    assert!(refusals("typedef I64 MyInt;\nclass P { I64 x; };\ntypedef P P2;\nI64 Main()\n{\n  P2 v;\n  v.x=1;\n  return sizeof(MyInt)+sizeof(P2)+v.x;\n}\n").is_empty());
    // An enum constant used to be one of these gaps; it is now a number. The test
    // stays here so a regression puts it back under the same name.
    assert!(refusals("enum {A=40,B=2};\nI64 Main()\n{\n  return A+B;\n}\n").is_empty());
}

#[test]
fn a_global_pointer_set_to_null_is_a_zero() {
    // `CMathODE *ode=NULL;` is the first line of thirteen files in the TempleOS
    // mirror; a pointer slot that cannot hold NULL refuses the whole file.
    let a = asm("class M\n{\n  I64 x;\n};\nM *ode=NULL;\nI64 main()\n{\n  return 42;\n}\n");
    assert!(a.contains("ode:"), "{}", a);
    assert!(a.contains(".quad 0"), "{}", a);
}

#[test]
fn a_string_in_a_global_class_instance_is_written_as_bytes() {
    // `N gn={"abc",5};` writes the text into the byte field, not the address of
    // the literal: the field is storage, so the bytes and the terminator go there.
    let a = asm("class N\n{\n  U8 name[8];\n  I64 v;\n};\nN gn={\"abc\",5};\nI64 main()\n{\n  return 42;\n}\n");
    assert!(a.contains(".byte 97"), "{}", a);
    assert!(a.contains(".byte 98"), "{}", a);
    assert!(a.contains(".byte 99"), "{}", a);
}

#[test]
fn a_field_read_off_a_call_that_returns_a_class_compiles() {
    // A class of sixteen bytes or less comes back in two registers, so `mk().x`
    // needs a temporary to point at; before that it was a refusal.
    let a = asm("class P\n{\n  I64 x,y;\n};\nP mk()\n{\n  P p;\n  p.x=40;\n  p.y=2;\n  return p;\n}\nI64 main()\n{\n  return mk().x+mk().y;\n}\n");
    assert!(a.contains("mk:"), "{}", a);
    assert!(a.contains("lea rax, [rbp"), "{}", a);
}

#[test]
fn class_layout_pads_a_field_to_its_alignment() {
    // `class A{U8 b; I64 v;};` puts `v` at 8, not 1, and the class is 16 bytes.
    let a = asm("class A\n{\n  U8 b;\n  I64 v;\n};\nI64 Size()\n{\n  return sizeof(A);\n}\n");
    assert!(a.contains("mov rax, 16"), "{}", a);
}

#[test]
fn a_field_offset_follows_the_padding() {
    let a = asm("class A\n{\n  U8 b;\n  I64 v;\n};\nI64 Off()\n{\n  return offset(A.v);\n}\n");
    assert!(a.contains("mov rax, 8"), "{}", a);
}

#[test]
fn a_printed_double_goes_in_a_vector_register() {
    // printf reads a `%f` from xmm0; handing the bits over in rsi printed 0.000000.
    let a = asm("I64 main()\n{\n  F64 d=1.5;\n  \"%f\\n\", d;\n  return 0;\n}\n");
    assert!(a.contains("movq xmm0, rax"), "{}", a);
    assert!(a.contains("mov al, 1"), "{}", a);
}

#[test]
fn a_conditional_that_yields_a_class_hands_over_both_words() {
    // A class of nine to sixteen bytes is two words, and each branch of `c ? a : b`
    // has to produce both: loading only the first word left the second field at
    // whatever rdx held, so `t = c ? a : b;` answered 10 for fields 1 and 2 where C
    // answers 12.
    let a = asm(
        "class P\n{\n  I64 x;\n  I64 y;\n};\nI64 F(I64 c)\n{\n  P a;\n  P b;\n  P t;\n  a.x=1;\n  a.y=2;\n  b.x=3;\n  b.y=4;\n  t = c ? a : b;\n  return t.x+t.y;\n}\n",
    );
    assert!(a.contains("mov rdx, [rax+8]\n  mov rax, [rax]"), "{}", a);
    assert!(a.contains("mov [rcx+8], rdx"), "{}", a);
}

#[test]
fn a_conditional_that_yields_a_class_passes_it_as_two_registers() {
    // The argument has to be counted as two registers, or the callee reads its second
    // field out of whatever rsi happened to hold: `sum(c?a:b)` answered 4202540.
    let a = asm(
        "class P\n{\n  I64 x;\n  I64 y;\n};\nI64 sum(P p)\n{\n  return p.x*10+p.y;\n}\nI64 F(I64 c)\n{\n  P a;\n  P b;\n  return sum(c ? a : b);\n}\n",
    );
    assert!(a.contains("push rax\n  push rdx"), "{}", a);
    assert!(a.contains("pop rsi\n  pop rdi"), "{}", a);
}

#[test]
fn a_conditional_that_yields_a_class_can_be_returned() {
    // `return c ? a : b;` was refused as "not a variable"; the value is already the
    // two words the caller reads.
    let a = asm(
        "class P\n{\n  I64 x;\n  I64 y;\n};\nP ret(I64 c, P a, P b)\n{\n  return c ? a : b;\n}\n",
    );
    assert!(a.contains("mov rdx, [rax+8]"), "{}", a);
    assert!(a.contains(".Lret_ret:"), "{}", a);
}

#[test]
fn a_conditional_that_yields_a_class_can_be_a_field_or_an_element() {
    // A class value with no address of its own is spilled into a temporary when a
    // field or an element is what the program asks for: `v[0] = c ? a : b;` and
    // `(c?a:b).x` were refused as "this class value needs a variable, a field, an
    // element or a call that returns one".
    let a = asm("class P\n{\n  I64 x;\n  I64 y;\n};\nI64 F(I64 c)\n{\n  P a;\n  P b;\n  P v[2];\n  a.x=1;\n  a.y=2;\n  b.x=3;\n  b.y=4;\n  v[0] = c ? a : b;\n  return v[0].x + (c?a:b).y;\n}\n");
    assert!(a.contains("mov [rbp"), "{}", a);
    assert!(a.contains("lea rax, [rbp"), "{}", a);
}

#[test]
fn a_float_cast_to_a_narrow_integer_cuts_the_width() {
    // A cast to a narrow integer truncates, and it does so whether the value came
    // from an integer or a float: `(U8)(-2.9)` kept the whole -2 where the same
    // cast of an integer gives 254, and `(U32)(-2.9)` answered -2 where gcc
    // answers 4294967294.
    let a = asm("I64 F(F64 d)\n{\n  return (I64)(U8)d;\n}\n");
    assert!(a.contains("cvttsd2si rax, xmm0"), "{}", a);
    assert!(a.contains("movzx rax, al"), "{}", a);
    let b = asm("I64 G(F64 d)\n{\n  return (I64)(U32)d;\n}\n");
    assert!(b.contains("mov eax, eax"), "{}", b);
    let c = asm("I64 H(F64 d)\n{\n  return (I64)(I16)d;\n}\n");
    assert!(c.contains("movsx rax, ax"), "{}", c);
}

#[test]
fn a_wide_class_cannot_be_passed_through_a_vararg_list() {
    // A `...` function's extras are eight-byte words. A two-word class has no word to
    // pass: `F(1,p)` wrote the first word, left the second to whatever followed, and
    // `argv[1]` read past the array. An eight-byte class is a word - the kernel hands
    // `CDate` to `Print` all the time - so only the wider ones are refused.
    let (_, errors) = compile(&program(
        "class P\n{\n  I64 x;\n  I64 y;\n};\nI64 F(I64 a, ...)\n{\n  return argc;\n}\nI64 G()\n{\n  P p;\n  return F(1,p);\n}\n",
    ));
    assert!(!errors.is_empty(), "a wide class through `...` must be refused");
    let ok = asm(
        "class CDate\n{\n  U32 time;\n  I32 date;\n};\nI64 F(I64 a, ...)\n{\n  return argc;\n}\nI64 G()\n{\n  CDate d;\n  return F(1,d);\n}\n",
    );
    assert!(ok.contains("call F"), "{}", ok);
}

#[test]
fn a_conditional_with_one_float_branch_is_a_float() {
    // A float on either side makes the whole conditional a float and converts the
    // integer branch: `c ? 1 : 2.5` handed the caller an integer, so the double's
    // bits printed as 4612811918334230528.000000, and `c ? 2.5 : 1` printed the
    // integer 1 as a double's bits - 0.000000.
    let a = asm("F64 F(I64 c)\n{\n  return c ? 1 : 2.5;\n}\n");
    assert!(a.contains("cvtsi2sd xmm0, rax"), "{}", a);
    let b = asm("F64 G(I64 c)\n{\n  return c ? 2.5 : 1;\n}\n");
    assert!(b.contains("cvtsi2sd xmm0, rax"), "{}", b);
}

#[test]
fn a_dereferenced_function_pointer_is_called_by_its_address() {
    // `(*fp)(x)` is `fp(x)`: dereferencing a function pointer gives the function, and
    // the function's value is its address. Emitting the load read the first eight
    // bytes of the function's own code as an address and called that, so
    // `(*f.fp)(4)` segfaulted.
    let a = asm("class F\n{\n  I64 (*fp)(I64);\n  I64 tag;\n};\nI64 twice(I64 v)\n{\n  return v*2;\n}\nI64 G()\n{\n  F f;\n  f.fp=twice;\n  return (*f.fp)(4);\n}\n");
    assert!(a.contains("lea rax, [rip+twice]"), "{}", a);
    let calls = a.matches("call r11").count();
    assert_eq!(calls, 1, "{}", a);
    // The old shape read through rax twice - once for the pointer, once for the
    // function's own code - and called whatever that was.
    assert!(!a.contains("mov rax, [rax]\n  mov rax, [rax]"), "{}", a);
}

#[test]
fn a_chain_of_class_assignments_hands_the_value_on() {
    // An assignment's own value is the class that was assigned. The copy path left rax
    // holding the address of its temporary, so `c = d = e = mk(5,6);` gave `c` that
    // address's bytes and the chain broke.
    let a = asm("class P\n{\n  I64 x;\n  I64 y;\n};\nP mk(I64 a, I64 b)\n{\n  P p;\n  p.x=a;\n  p.y=b;\n  return p;\n}\nI64 F()\n{\n  P c;\n  P d;\n  P e;\n  c = d = e = mk(5,6);\n  return c.x;\n}\n");
    assert!(a.contains("mov rdx, [rax+8]\n  mov rax, [rax]"), "{}", a);
}

#[test]
fn a_row_of_a_two_dimensional_array_is_its_address() {
    // `P g[2][3]; P *row = g[1];` loaded the first field of `g[1][0]` as if it were a
    // pointer, so `row[2].y` read through 0 and segfaulted. An element that is itself
    // an array decays to its address, the way an array name does.
    let a = asm("class P\n{\n  I64 x;\n  I64 y;\n};\nI64 F()\n{\n  P g[2][3];\n  P *row = g[1];\n  return row[2].y;\n}\n");
    assert!(a.contains("imul rax, rcx"), "{}", a);
    assert!(!a.contains("mov rax, [rax]\n  mov [rbp"), "{}", a);
}

#[test]
fn a_field_of_a_call_through_a_field_has_a_type() {
    // `f.fp(q).x` reads a field of the result of a call made through a field, and the
    // callee's type is the pointer whose target is the return type. Without it the
    // field had no type and the statement was refused as a member access the backend
    // could not resolve.
    let a = asm("class P\n{\n  I64 x;\n  I64 y;\n};\nclass F\n{\n  P (*fp)(P);\n  I64 tag;\n};\nP twice(P p)\n{\n  return p;\n}\nI64 G()\n{\n  F f;\n  f.fp=twice;\n  P q;\n  return f.fp(q).x;\n}\n");
    assert!(a.contains("call r11"), "{}", a);
    // `(*fp)(x)` keeps the pointer its function returns: stripping it again read a
    // `CDocEntry *` as the class itself.
    let b = asm("class D\n{\n  I64 a;\n  I64 b;\n  I64 c;\n};\nD *fp(D *d);\nI64 H(D *q)\n{\n  D *doc;\n  doc = (*fp)(q);\n  return doc->a;\n}\n");
    assert!(!b.is_empty(), "{}", b);
}

#[test]
fn a_dereferenced_class_pointer_is_a_class_argument() {
    // `*p` on a class pointer is a class lvalue like a name, a field or an element, and
    // it takes the same two registers: `sum(*(pv+2))` passed one word, so the callee
    // read its second field out of whatever rsi held.
    let a = asm("class P\n{\n  I64 x;\n  I64 y;\n};\nI64 sum(P p)\n{\n  return p.x*10+p.y;\n}\nI64 F(P *pv)\n{\n  return sum(*(pv+2));\n}\n");
    assert!(a.contains("push qword ptr [rax]"), "{}", a);
    assert!(a.contains("push qword ptr [rax+8]"), "{}", a);
}

#[test]
fn a_print_of_a_64_bit_value_widens_the_format() {
    // HolyC's `%d` reads the argument as an I64 (TempleOS Kernel/StrPrint.HC,
    // `case 'd'`: `m=argv[cur_arg++]; if (m(I64)<0)`), and the host's printf reads
    // `%d` as a 32-bit int. Passing the format through untouched printed the low
    // half of every 64-bit value: `"%d\n",4294967296;` printed 0.
    let a = asm("I64 main()\n{\n  I64 x=4294967296;\n  \"%d\\n\",x;\n  return 0;\n}\n");
    assert!(rodata(&a).contains("%ld"), "{}", a);
    // A narrower argument keeps the width it has: printf reads an int there, and
    // that is what the value is.
    let b = asm("I64 main()\n{\n  I32 n=5;\n  \"%d\\n\",n;\n  return 0;\n}\n");
    assert!(rodata(&b).contains("%d") && !rodata(&b).contains("%ld"), "{}", b);
    // A conversion the source already widened is not widened twice.
    let c = asm("I64 main()\n{\n  I64 x=5;\n  \"%ld\\n\",x;\n  return 0;\n}\n");
    assert!(rodata(&c).contains("%ld") && !rodata(&c).contains("%lld"), "{}", c);
    // A float conversion is untouched, and a literal percent stays two characters
    // for the host's printf, which prints it as one the same way HolyC does.
    let d = asm("I64 main()\n{\n  F64 v=1.5;\n  \"100%% %f\\n\",v;\n  return 0;\n}\n");
    assert!(rodata(&d).contains("100%% %f"), "{}", d);
}

#[test]
fn a_print_with_an_odd_stack_argument_keeps_the_stack_aligned() {
    let a = asm("I64 main()\n{\n  \"%d %d %d %d %d %d %d %d\\n\", 1,2,3,4,5,6,7,8;\n  return 0;\n}\n");
    assert!(a.contains("sub rsp, 8"), "{}", a);
}

#[test]
fn a_float_parameter_arrives_in_a_vector_register() {
    // The C ABI passes a double in xmm0, not in rdi.
    let a = asm("F64 twice(F64 x)\n{\n  return x*2.0;\n}\nI64 main()\n{\n  return (I64)twice(1.5);\n}\n");
    assert!(a.contains("movq [rbp-8], xmm0"), "{}", a);
}

#[test]
fn a_float_call_hands_over_and_reads_back_a_vector_register() {
    let a = asm("F64 twice(F64 x)\n{\n  return x*2.0;\n}\nI64 main()\n{\n  return (I64)twice(1.5);\n}\n");
    assert!(a.contains("call twice\n  movq rax, xmm0"), "{}", a);
    assert!(a.contains("movq xmm0, rax\n  call twice"), "{}", a);
}

#[test]
fn a_class_with_a_float_field_is_split_across_the_two_register_files() {
    // `class CS{I64 a; F64 b;};` is one INTEGER eightbyte and one SSE eightbyte
    // in C: word 0 in rdi, word 1 in xmm0.
    let a = asm("class CS\n{\n  I64 a;\n  F64 b;\n};\nI64 sumcs(CS s);\nI64 main()\n{\n  CS s;\n  s.a=4;\n  s.b=5.5;\n  return sumcs(s);\n}\n");
    assert!(a.contains("movq xmm0, rax\n  pop rdi\n  call sumcs"), "{}", a);
}

#[test]
fn a_class_with_a_float_field_comes_back_split_too() {
    let a = asm("class CS\n{\n  I64 a;\n  F64 b;\n};\nCS mkcs();\nI64 main()\n{\n  CS s=mkcs();\n  return s.a;\n}\n");
    assert!(a.contains("movq rdx, xmm0"), "{}", a);
}

#[test]
fn running_out_of_integer_registers_leaves_the_vector_ones_free() {
    // Seven integer arguments put the seventh on the stack; the doubles that
    // follow still go in xmm0 and xmm1, the way C passes them.
    let a = asm("F64 mix(I64 a,I64 b,I64 c,I64 d,I64 e,I64 f,I64 g,F64 x,F64 y);\nI64 main()\n{\n  return (I64)mix(1,2,3,4,5,6,7,1.5,2.5);\n}\n");
    assert!(a.contains("movq xmm0, rax"), "{}", a);
    assert!(a.contains("movq xmm1, rax"), "{}", a);
    assert!(a.contains("sub rsp, 8"), "{}", a);
}

#[test]
fn an_indirect_call_returns_the_type_its_pointer_names() {
    // `F64 (*p)(F64)=Twice; p(1.5)` had no type at all, so its result went to an
    // integer register and a `%f` print of it read whatever xmm0 held.
    let a = asm("F64 Twice(F64 x)\n{\n  return x*2.0;\n}\nI64 main()\n{\n  F64 (*p)(F64)=Twice;\n  \"%f\\n\", p(1.5);\n  return 0;\n}\n");
    assert!(a.contains("call r11\n  movq rax, xmm0"), "{}", a);
    assert!(a.contains("mov al, 1"), "{}", a);
}

#[test]
fn a_narrow_cast_truncates_wherever_it_stands() {
    // `(U8)540` is 28 in an argument and in a comparison, not only in a store.
    let a = asm("I64 main()\n{\n  U16 a=540;\n  return (U8)a;\n}\n");
    assert!(a.contains("movzx rax, al"), "{}", a);
    let b = asm("I64 main()\n{\n  I64 n=-200;\n  return (I8)n;\n}\n");
    assert!(b.contains("movsx rax, al"), "{}", b);
}

#[test]
fn a_u32_minus_an_i64_is_a_64_bit_subtraction() {
    // The left operand's type is not the expression's type: `u-b` with a U32 and
    // an I64 is an I64 subtraction in C, and cutting it to 32 bits answered
    // 4294967196 where -100 was right.
    let a = asm("I64 main()\n{\n  U32 u=100;\n  I64 b=200;\n  return u - b;\n}\n");
    assert!(!a.contains("mov eax, eax"), "{}", a);
}

#[test]
fn a_doldoc_string_is_an_address_in_a_global_table() {
    // `U8 *imgs[N]={NULL,$IB,"<NOT>",BI=1$,"plain"};` is how the mirror writes its
    // icon tables. The pointer slot path knew a string literal, an address and a
    // function name, so the whole table was refused as "a value that is not a
    // constant" and twelve files in the mirror had no assembly over it.
    let a = asm("U8 *imgs[3]={NULL,$IB,\"<NOT>\",BI=1$,\"plain\"};\n");
    assert!(a.contains(".globl imgs"), "{}", a);
    // The DolDoc text is stored as its own bytes, so the first byte is the `$` that
    // opens the command: 36.
    assert!(a.contains(".byte 36"), "{}", a);
}

#[test]
fn a_global_pointer_table_holds_addresses_not_numbers() {
    // The slot is eight bytes and a number there would be a pointer to nothing, so
    // each element must be a label. `NULL` is the one value that really is zero.
    let a = asm("U8 *names[2]={\"ab\",NULL};\n");
    assert!(a.contains(".globl names"), "{}", a);
    assert!(a.contains(".quad 0"), "{}", a);
    assert!(!a.contains("errors"), "{}", a);
}

#[test]
fn an_indirect_call_converts_an_integer_argument_to_a_double_parameter() {
    // `F64 (*dp)(F64,F64)=dadd; dp(7,1)` handed the 7 over in an integer register
    // and printed 1.000000 where C prints 8.000000. The parameter list comes from
    // the pointer's declarator, so both arguments are converted before they go into
    // the vector registers.
    let a = asm(
        "F64 dadd(F64 a,F64 b)\n{\n  return a+b;\n}\nI64 main()\n{\n  F64 (*dp)(F64,F64)=dadd;\n  return (I64)dp(7,1);\n}\n",
    );
    assert!(a.contains("cvtsi2sd"), "{}", a);
    assert!(a.contains("movq xmm1, rax"), "{}", a);
}

#[test]
fn a_print_with_no_format_takes_the_values_own() {
    // `"" x;` is a print whose format is the value's type: `%ld` for an `I64`.
    let a = asm("I64 main()\n{\n  I64 x=3;\n  \"\" x;\n  return 0;\n}\n");
    assert!(a.contains("printf"), "{}", a);
    assert!(a.contains(".Lstr"), "{}", a);
}

#[test]
fn a_global_pointer_slot_holds_the_address_of_a_global() {
    // `I64 *p=&v;` at file scope is an address, not a number: writing the value of
    // `v` into the slot would make `p` point at nothing, and zero would be the silent
    // wrong answer this path exists to avoid.
    let a = asm("I64 v=7;\nI64 *p=&v;\n");
    assert!(a.contains(".globl p"), "{}", a);
    assert!(a.contains(".quad v"), "{}", a);
}

#[test]
fn a_global_function_pointer_holds_a_function_name() {
    // The name of a function is its address, so the slot takes a label.
    let a = asm("U0 f()\n{\n}\nU0 (*fp)()=f;\n");
    assert!(a.contains(".globl fp"), "{}", a);
    assert!(a.contains(".quad f"), "{}", a);
}

#[test]
fn a_concatenated_literal_is_one_address() {
    // `"a" "b"` is one string in HolyC, so a pointer to it points at the joined text.
    let a = asm("U8 *s=\"a\" \"b\";\n");
    assert!(a.contains(".globl s"), "{}", a);
    assert!(a.contains(".quad .Lstr"), "{}", a);
    assert!(a.contains(".byte 97"), "{}", a);
    assert!(a.contains(".byte 98"), "{}", a);
}

#[test]
fn a_files_top_level_statements_run_before_the_entry() {
    // HolyC runs a file's top-level statements when the file is loaded, and this
    // backend used to drop them without a word: `I64 g=1; g=5; I64 main(){return g;}`
    // compiled and returned 1. They are a function of their own, and the entry point
    // calls it before its body.
    let a = asm("I64 g=1;\ng=5;\nI64 main()\n{\n  return g;\n}\n");
    assert!(a.contains(".globl __toplevel"), "{}", a);
    let entry = a.find("main:").unwrap_or(0);
    let call = a.find("call __toplevel").unwrap_or(0);
    assert!(call > entry, "the entry must call __toplevel first: {}", a);
}

#[test]
fn a_file_without_top_level_statements_gets_no_toplevel_function() {
    // A `call __toplevel` with no such function is an undefined symbol at link time,
    // so the function and the call are both only there when there is something in it.
    let a = asm("I64 main()\n{\n  return 0;\n}\n");
    assert!(!a.contains("__toplevel"), "{}", a);
}

#[test]
fn a_holyc_main_runs_the_top_level_statements_too() {
    // `Main` is reached through the C entry point this backend writes, and the call
    // to the top-level code is inside `Main`, so both spellings behave the same.
    let a = asm("I64 g=1;\ng=5;\nU0 Main()\n{\n}\n");
    assert!(a.contains(".globl Main"), "{}", a);
    assert!(a.contains("call __toplevel"), "{}", a);
    assert!(a.contains("call Main"), "{}", a);
}

#[test]
fn a_class_name_resolves_to_the_definition_the_using_file_wrote() {
    // A tree defines the same class name in several files - `MyMass` is seven - and
    // each file means its own. The definition the using file wrote wins, then one
    // from the same directory, then the last in the program: the same rule the
    // semantic pass applies, so the two cannot disagree about a field's offset.
    // The last definition here puts `b` first, so "last wins" would give offset 0 and
    // the using file's own definition gives 8.
    use holycpp::ast::Item;
    let mut using = program("class S\n{\n  I64 a;\n  I64 b;\n};\nI64 Use()\n{\n  S s;\n  s.b=7;\n  return s.b;\n}\n");
    let mut other = program("class S\n{\n  I64 b;\n  I64 a;\n};\n");
    for item in &mut using.items {
        match item {
            Item::Class(c) => c.file = "dir/using.HC".to_string(),
            Item::Function(f) => f.file = "dir/using.HC".to_string(),
            _ => {}
        }
    }
    for item in &mut other.items {
        if let Item::Class(c) = item {
            c.file = "dir/zzz.HC".to_string();
        }
    }
    let mut items = using.items;
    items.extend(other.items);
    let merged = Program {
        items,
        fn_sigs: Default::default(),
    };
    let (text, errors) = compile(&merged);
    assert!(errors.is_empty(), "codegen errors: {:?}", errors);
    assert!(text.contains("add rax, 8"), "{}", text);
}

#[test]
fn a_function_address_in_an_initialiser_is_data() {
    // `&Fn` in a global initialiser is the address of code, which is what the slot
    // wants. `Demo/Lectures/PCIInterrupts.HC` builds its interrupt vector table this
    // way, and refusing the address sent the whole list to `__toplevel`, where an
    // initialiser list cannot be written: the file lost its assembly over it.
    let a = asm("U0 A()\n{\n}\nU0 B()\n{\n}\nI64 v[2]={&A,&B};\nU0 Main()\n{\n}\n");
    assert!(a.contains("  .quad A\n"), "{}", a);
    assert!(a.contains("  .quad B\n"), "{}", a);
    assert!(!a.contains(".zero 16"), "the slots are filled, not zeroed:\n{}", a);
}

#[test]
fn a_three_byte_class_is_copied_byte_by_byte() {
    // `class T{U8 a,b,c;}` is three bytes, and `arr[1]=arr[2]` stored a whole word:
    // the five bytes after the element were clobbered, so the next element's first
    // fields read back as zeros - a silent wrong answer with no error anywhere.
    // The copy is by the class's size, byte for byte.
    let a = asm("class T\n{\n  U8 a,b,c;\n};\nU0 Main()\n{\n  T arr[3];\n  arr[1]=arr[2];\n}\n");
    assert!(a.contains("mov dl, [rax+2]"), "{}", a);
    assert!(a.contains("mov [rcx+2], dl"), "{}", a);
}

#[test]
fn a_class_result_is_passed_to_the_next_call_as_two_words() {
    // `take(mk(7))` hands a class of nine to sixteen bytes straight to another call.
    // The result comes back in rax:rdx and both words have to go on the stack, or the
    // callee reads the second one out of whatever rsi happened to hold: 194 where
    // gcc says 80, with no error anywhere.
    let a = asm(
        "class M\n{\n  I64 x;\n  U8 a;\n  U8 b;\n  U8 c;\n  U8 d;\n};\nM mk(I64 v)\n{\n  M m;\n  return m;\n}\nI64 take(M m)\n{\n  return m.x;\n}\nI64 main()\n{\n  return take(mk(7));\n}\n",
    );
    assert!(a.contains("  push rax\n  push rdx\n"), "{}", a);
    assert!(a.contains("  pop rsi\n  pop rdi\n"), "{}", a);
}

#[test]
fn a_class_result_through_a_function_pointer_is_two_words() {
    // `fp(mk(7))`: a call through a pointer whose argument is a class of nine to
    // sixteen bytes returned by another call. Only the first word travelled, so the
    // callee read the second out of whatever rsi held: 222 where gcc says 71.
    let a = asm(
        "class M\n{\n  I64 x;\n  U8 a;\n  U8 b;\n  U8 c;\n  U8 d;\n};\nM mk(I64 v)\n{\n  M m;\n  return m;\n}\nI64 take(M m)\n{\n  return m.x;\n}\nI64 main()\n{\n  I64 (*fp)(M)=take;\n  return fp(mk(7));\n}\n",
    );
    assert!(a.contains("  push rax\n  push rdx\n"), "{}", a);
}

#[test]
fn a_class_result_past_the_sixth_register_goes_on_the_stack() {
    // Six integer arguments spend rdi..r9, so a class of nine to sixteen bytes that
    // follows goes on the stack. With a call's result as that argument there is no
    // address to push from, and the build stopped with "this expression is not
    // assignable yet"; the value is in rax:rdx, and both words go on the stack.
    let a = asm(
        "class M\n{\n  I64 x;\n  U8 a;\n  U8 b;\n  U8 c;\n  U8 d;\n};\nM mk(I64 v)\n{\n  M m;\n  return m;\n}\nI64 many(I64 p, I64 q, I64 r, I64 s, I64 t, I64 u, M m)\n{\n  return m.x;\n}\nI64 main()\n{\n  return many(1,2,3,4,5,6, mk(40));\n}\n",
    );
    assert!(a.contains("  push rdx\n  push rax\n"), "{}", a);
}

#[test]
fn a_signed_byte_field_is_read_with_a_sign() {
    // `class T{I8 a;}` holds -1 as 0xff, and reading it back with a zero extension
    // printed 255 - a silent wrong answer, and the same for a byte reached through a
    // pointer. The two-byte and four-byte paths already chose the extension by the
    // type; the one-byte path did not.
    let a = asm("class T\n{\n  I8 a;\n};\nU0 Main()\n{\n  T t;\n  t.a=-1;\n  \"%ld\\n\", t.a;\n}\n");
    assert!(a.contains("movsx rax, byte ptr [rax]"), "{}", a);
}

#[test]
fn a_class_declaration_loads_both_words_of_a_class_value() {
    // `F g=f;` with a class of nine to sixteen bytes stored rax and rdx, but only the
    // first word was ever loaded: `g`'s second half came out as whatever rdx held,
    // which printed 0.000000 where gcc prints 2.250000.
    let a = asm("class F\n{\n  F32 a;\n  F64 b;\n};\nU0 Main()\n{\n  F f;\n  F g=f;\n  \"%f\\n\", g.b;\n}\n");
    assert!(a.contains("mov rdx, [rax+8]"), "{}", a);
    assert!(a.contains("mov rax, [rax]"), "{}", a);
}

#[test]
fn a_comparison_against_nan_is_false_like_c() {
    // `ucomisd` sets ZF, PF and CF together for an unordered pair, so `setb` and
    // `sete` answered true: `nan==nan` printed 1 where C prints 0, `nan!=nan` printed
    // 0 where C prints 1, and `nan<1.0` printed 1 where C prints 0. The four
    // comparisons that would answer true for unordered consult the parity flag.
    let a = asm("U0 Main()\n{\n  F64 z=0.0;\n  F64 nan=z/z;\n  if (nan==nan) \"eq\\n\";\n  if (nan<1.0) \"lt\\n\";\n}\n");
    assert!(a.contains("sete al\n  setnp cl\n  and al, cl"), "{}", a);
    assert!(a.contains("setb al\n  setnp cl\n  and al, cl"), "{}", a);
}

#[test]
fn a_call_inside_a_binary_expression_keeps_the_stack_aligned() {
    // `t = t + Row(5)` pushes `t` while `Row` runs, and the padding a call computes
    // did not know that slot was there: it aligned to a stack that had already moved
    // by eight, and the `printf` inside `Row` died on a `movaps` - a segfault with no
    // compile-time complaint.
    let a = asm("I64 Row(I64 c)\n{\n  return c;\n}\nI64 main()\n{\n  I64 t=0;\n  t = t + Row(5);\n  return t;\n}\n");
    let call = a.find("call Row").expect("no call");
    let pad = &a[..call];
    let subs = pad.matches("sub rsp, 8").count();
    // The destination address and the left side are both on the stack when the call
    // runs, which leaves the stack where it started: a pad here would move it off
    // the sixteen-byte boundary the call needs.
    assert_eq!(subs, 0, "{}", a);
    assert_eq!(pad.matches("push rax").count(), 3, "{}", a);
}

#[test]
fn a_call_inside_a_printf_argument_keeps_the_stack_aligned() {
    // `printf("%ld\n", run(6))` pushes the format before it evaluates `run`, and the
    // pushes a printf holds were not counted while its arguments were evaluated: `run`
    // was entered with rsp eight bytes off sixteen, so the `printf` inside `run` died
    // on an aligned move. A segfault, and no compile-time complaint.
    let a = asm("I64 run(I64 n)\n{\n  F64 acc=1.5;\n  \"%ld\\n\", (I64)acc;\n  return (I64)acc + n;\n}\nI64 main()\n{\n  \"%ld\\n\", run(6);\n  return 42;\n}\n");
    let call = a.find("call run").expect("no call to run");
    // The format is on the stack when `run` is called, so the call needs its own pad
    // to put rsp back on the boundary.
    let before = &a[..call];
    assert!(before.contains("sub rsp, 8"), "{}", a);
    let inner = a.find("call printf").expect("no printf");
    let outer = a.rfind("call printf").expect("no printf");
    assert_ne!(inner, outer, "{}", a);
}

/// Name the file each item came from, the way the tree walk does.
fn tag(items: &mut [holycpp::ast::Item], file: &str) {
    for item in items.iter_mut() {
        match item {
            holycpp::ast::Item::Class(c) => c.file = file.to_string(),
            holycpp::ast::Item::Function(f) => f.file = file.to_string(),
            holycpp::ast::Item::Decl(d) => d.file = file.to_string(),
            _ => {}
        }
    }
}

#[test]
fn a_kernel_global_is_what_a_demo_file_means_by_the_name() {
    // `Demo/Games/CharDemo.HC` uses `text.font` and includes nothing: the kernel's
    // `CTextGlbls text` is in every program, because a program compiles inside the
    // running system. `Demo/Games/Maze.HC` declares a `U32 text[4][8]` in the same
    // directory, and the backend's rule - own file, then a neighbour - picked that
    // one and refused `U32 has no field font` in a tree whose checker had already
    // stopped saying it. The backend follows the checker's order now: own file, then
    // the kernel's, then the nearest neighbour.
    let mut kernel = program(
        "union U32\n{\n  U8i u8[4];\n};\nclass CTextGlbls\n{\n  U8 *font;\n};\nCTextGlbls text;\n",
    );
    tag(&mut kernel.items, "/srv/TempleOSCD/Kernel/KGlbls.HC");
    let mut maze = program("U32 text[4][8];\n");
    tag(&mut maze.items, "Demo/Games/Maze.HC");
    let mut user = program("U8 *old_font;\nU0 Main()\n{\n  old_font = text.font;\n}\n");
    tag(&mut user.items, "Demo/Games/CharDemo.HC");
    let mut merged = Program {
        items: Vec::new(),
        fn_sigs: Default::default(),
    };
    merged.items.extend(kernel.items);
    merged.items.extend(maze.items);
    merged.items.extend(user.items);
    let (a, errors) = compile(&merged);
    assert!(errors.is_empty(), "codegen errors: {:?}", errors);
    // The kernel's `font` is the first field of an eight-byte class, so the load is
    // the address of `text` read through, not an index into a `U32` array.
    assert!(a.contains("text"), "{}", a);
}

#[test]
fn a_field_of_an_assignment_reads_the_assigned_class() {
    // `(q = mk(7,8)).x` leaves the assigned class in rax:rdx, because a chain reads
    // that value, so a field of it has to be spilled to a temporary first. It was
    // refused with "this class value needs a variable, a field, an element or a call
    // that returns one", and gcc answers 7.
    let a = asm("class P\n{\n  I64 x;\n  I64 y;\n};\nP mk(I64 a, I64 b)\n{\n  P p;\n  p.x=a;\n  p.y=b;\n  return p;\n}\nU0 Main()\n{\n  P q;\n  \"%d %d\\n\", (q = mk(7,8)).x, q.y;\n}\n");
    assert!(a.contains("lea rax, [rbp"), "{}", a);
}

#[test]
fn a_call_inside_an_index_keeps_the_stack_aligned() {
    // `arr[printf("xy\n") % 2].x` puts the array's base address on the stack and then
    // evaluates the index, which is a call: the base push was not counted, so `printf`
    // was entered with rsp eight bytes off sixteen and died on an aligned move. No
    // output, exit 139, nothing said at compile time.
    // Three words are on the stack when the index's call runs - the format, the first
    // argument and the array's base - so the call needs a pad word of its own.
    let a = asm("class P\n{\n  I64 x;\n  I64 y;\n};\nU0 Main()\n{\n  P arr[2];\n  arr[0].x=10;\n  arr[1].x=20;\n  \"%d %d\\n\", 1, arr[printf(\"xy\\n\") % 2].x;\n}\n");
    let call = a.find("call printf").expect("no printf");
    assert!(a[..call].contains("sub rsp, 8"), "{}", a);
}

#[test]
fn a_call_in_a_register_argument_keeps_the_stack_aligned() {
    // Seven arguments put one word on the stack, and the first argument is a call:
    // the stack argument was already pushed when `pr` ran, so `pr` was entered eight
    // bytes off sixteen and the printf inside it died on an aligned move. The push
    // and the pad are counted while the arguments are evaluated now.
    // `seven(pr(1), pr(2), pr(3), 4, 5, 6, 7)` holds one word of stack argument and
    // grows to two while the register arguments are evaluated, so both calls that run
    // with an odd number of words held need a pad of their own. The runtime witness is
    // `probes/l43.HC` and `probes/l44.HC`, which print and exit the way gcc does; this
    // pins the shape the fix produces.
    let a = asm("I64 pr(I64 n)\n{\n  \"p %d\\n\", n;\n  return n;\n}\nI64 seven(I64 a, I64 b, I64 c, I64 d, I64 e, I64 f, I64 g)\n{\n  return a+b+c+d+e+f+g;\n}\nU0 Main()\n{\n  I64 r = seven(pr(1), pr(2), pr(3), 4, 5, 6, 7);\n  \"%d\\n\", r;\n}\n");
    assert_eq!(a.matches("sub rsp, 8").count(), 2, "{}", a);
    // The stack word and the pad are released after the call to `seven`.
    let outer = a.find("call seven").expect("no call to seven");
    assert!(a[outer..].contains("add rsp, 16"), "{}", a);
}

#[test]
fn a_local_array_started_from_calls_is_stored_element_by_element() {
    // `I64 a[4]={f(1),f(2)};` is not a constant table, so the brace emitter refused it
    // with "this initialiser is not data the backend can write" - while C runs it and
    // the comma form `I64 a[3]=1,2,3;` already stored element by element. Each element
    // is now evaluated and stored at its own offset, and the runtime witness is
    // `probes/l62.HC`, whose integers, pointer array and class-from-call initialiser all
    // print and exit the way gcc does.
    let a = asm("I64 f(I64 n)\n{\n  return n+1;\n}\nU0 Main()\n{\n  I64 a[4] = {f(1), f(2), 9, 4};\n  \"%d %d %d %d\\n\", a[0], a[1], a[2], a[3];\n}\n");
    let main = &a[a.find("Main:").expect("no Main")..];
    assert_eq!(main.matches("call f").count(), 2, "{}", a);
    // Two elements came from calls and two are constants, all four into the frame.
    assert_eq!(main.matches("mov [rbp-").count(), 4, "{}", a);
    assert!(main.contains("mov [rbp-32], rax"), "{}", a);
    assert!(main.contains("mov [rbp-8], rax"), "{}", a);
}

#[test]
fn a_class_local_started_from_calls_stores_each_field() {
    // The same refusal covered `P q={f(10),f(20)};` and `P g[2]={mk(1),mk(4)};`: a class
    // local, or an array of classes, started from values that are not constants. Fields
    // are stored at the offsets the class layout gives them, and a class value is copied
    // into its own element. The runtime witness is `probes/l65.HC`, which starts a
    // sixteen-byte class array from calls, a brace list from calls, and a twenty-four
    // byte class array from calls, printing and exiting the way gcc does.
    let a = asm("class P\n{\n  I64 a;\n  I64 b;\n};\nI64 f(I64 n)\n{\n  return n+1;\n}\nP mk(I64 n)\n{\n  P p;\n  p.a=n;\n  p.b=n*2;\n  return p;\n}\nU0 Main()\n{\n  P q = {f(10), f(20)};\n  P g[2] = {mk(3), mk(4)};\n  \"%d %d %d %d\\n\", q.a, q.b, g[1].a, g[1].b;\n}\n");
    let main = &a[a.find("Main:").expect("no Main")..];
    // The brace local's fields go to their own offsets from two calls, and each class
    // value is copied into its element's slot.
    assert_eq!(main.matches("call f").count(), 2, "{}", a);
    assert_eq!(main.matches("call mk").count(), 2, "{}", a);
    for at in ["mov [rbp-16], rax", "mov [rbp-8], rax"] {
        assert!(main.contains(at), "missing {} in {}", at, a);
    }
}

#[test]
fn a_nested_class_field_and_a_mixed_list_are_stored_at_their_offsets() {
    // `Q q={1,mk(4)};` puts a class value into a field that is itself a class, and
    // `P g[2]={mk(1),{f(4),f(5)}};` mixes a class value with a brace list in one array.
    // Both are initialisers C runs. The runtime witness is `probes/l66.HC` (nested field,
    // exit 33) and `probes/l67.HC` (unsized array from calls and the mixed list, exit 0),
    // each printing the same lines as gcc.
    let a = asm("class P\n{\n  I64 a;\n  I64 b;\n};\nclass Q\n{\n  I64 tag;\n  P p;\n};\nP mk(I64 n)\n{\n  P p;\n  p.a=n;\n  p.b=n*2;\n  return p;\n}\nU0 Main()\n{\n  Q q = {1, mk(4)};\n  \"%d %d %d\\n\", q.tag, q.p.a, q.p.b;\n}\n");
    let main = &a[a.find("Main:").expect("no Main")..];
    // The tag goes to the object's first word and the class field's two words to the
    // eight and sixteen bytes after it.
    assert!(main.contains("call mk"), "{}", a);
    assert!(main.contains("mov [rbp-24], rax"), "{}", a);
    assert!(main.contains("mov [rbp-16], rdx"), "{}", a);
    assert!(main.contains("mov [rbp-8], rdx"), "{}", a);
}

#[test]
fn a_field_that_is_an_array_and_an_unsized_class_array_take_their_values() {
    // `A s={7,{f(1),f(2),f(3)}};` starts a field that is an array of scalars from a brace
    // list, and `P g[]={mk(1),mk(2)};` is an unsized array of classes, whose frame slot
    // was sized from an array of no length before. The runtime witness is `probes/l69.HC`,
    // which prints the same four lines as gcc and exits 0.
    let a = asm("class A\n{\n  I64 tag;\n  I64 v[3];\n};\nI64 f(I64 n)\n{\n  return n+1;\n}\nU0 Main()\n{\n  A s = {7, {f(1), f(2), f(3)}};\n  \"%d %d %d %d\\n\", s.tag, s.v[0], s.v[1], s.v[2];\n}\n");
    let main = &a[a.find("Main:").expect("no Main")..];
    // The tag goes to the object's first word and the three elements to the words after
    // it, each from its own call.
    assert_eq!(main.matches("call f").count(), 3, "{}", a);
    for at in ["mov [rbp-32], rax", "mov [rbp-24], rax", "mov [rbp-16], rax", "mov [rbp-8], rax"] {
        assert!(main.contains(at), "missing {} in {}", at, a);
    }
    let b = asm("class P\n{\n  I64 a;\n  I64 b;\n};\nP mk(I64 n)\n{\n  P p;\n  p.a=n;\n  p.b=n*2;\n  return p;\n}\nU0 Main()\n{\n  P g[] = {mk(1), mk(2)};\n  \"%d %d\\n\", g[0].a, g[1].b;\n}\n");
    let main = &b[b.find("Main:").expect("no Main")..];
    // Two elements, each with room for its two words: the frame is 32 bytes, not none.
    assert_eq!(main.matches("call mk").count(), 2, "{}", b);
    let frame: i64 = main
        .split("sub rsp, ")
        .nth(1)
        .and_then(|rest| rest.split('\n').next())
        .and_then(|n| n.trim().parse().ok())
        .expect("no frame size");
    assert!(frame >= 32, "a frame of {} cannot hold two 16-byte elements: {}", frame, b);
}

#[test]
fn a_string_and_a_class_array_fill_their_fields() {
    // `T a={f(5),"Name1"};` puts a call in one field and a string in the next: the string is
    // bytes into the `U8` array, each one a store, with a terminator when there is room.
    // `H h={9,{mk(1),{f(4),f(7)}}};` is an array of classes as a field, each element its
    // own shape. Both are initialisers C runs, and both used to be refused. The runtime
    // witness is `probes/l70.HC` (exit 10) and `probes/l71.HC` (exit 10), each printing
    // what gcc prints.
    let a = asm("class T\n{\n  I64 time;\n  U8 name[8];\n};\nI64 f(I64 n)\n{\n  return n*2;\n}\nU0 Main()\n{\n  T a = {f(5), \"Name1\"};\n  \"%d %s\\n\", a.time, a.name;\n}\n");
    let main = &a[a.find("Main:").expect("no Main")..];
    // The aggregate is zeroed first, then the call's value goes to the first field and the
    // five characters and their terminator to the bytes after it.
    assert!(main.contains("mov qword ptr [rbp-16], 0"), "{}", a);
    assert!(main.contains("call f"), "{}", a);
    assert_eq!(main.matches("mov byte ptr [rbp-").count(), 6, "{}", a);
    for b in ["mov byte ptr [rbp-8], 78", "mov byte ptr [rbp-7], 97", "mov byte ptr [rbp-3], 0"] {
        assert!(main.contains(b), "missing {} in {}", b, a);
    }
}

#[test]
fn an_array_field_takes_class_values_with_the_braces_elided() {
    // `H h={9,mk(1),mk(2)};` is the same initialiser as `H h={9,{mk(1),mk(2)}};` with the
    // inner braces left out, which C allows for a struct-typed element. Each value is
    // copied into its own element. The runtime witness is `probes/l75.HC`, which prints
    // `9 1 3 2 6` and `5 3 9 0 0` like gcc and exits 6.
    let a = asm("class P\n{\n  I64 a;\n  I64 b;\n};\nclass H\n{\n  I64 tag;\n  P ps[2];\n};\nP mk(I64 n)\n{\n  P p;\n  p.a=n;\n  p.b=n*3;\n  return p;\n}\nU0 Main()\n{\n  H h = {9, mk(1), mk(2)};\n  \"%d %d %d\\n\", h.tag, h.ps[0].a, h.ps[1].b;\n}\n");
    let main = &a[a.find("Main:").expect("no Main")..];
    assert_eq!(main.matches("call mk").count(), 2, "{}", a);
    // The tag, then each element's two words, at the field's own offsets.
    assert!(main.contains("mov [rbp-40], rax"), "{}", a);
    for at in ["mov [rbp-32], rdx", "mov [rbp-24], rdx", "mov [rbp-16], rdx", "mov [rbp-8], rdx"] {
        assert!(main.contains(at), "missing {} in {}", at, a);
    }
}

#[test]
fn the_power_operator_computes_in_floating_point() {
    // `2`3` with both operands integers was refused outright. TempleOS computes it in
    // floating point - `SYS_POW` in `Kernel/KMathA.HC` takes base and exponent as
    // doubles, answers in rax and truncates with `FISTTP` - so the integers are
    // converted, libm's `pow` runs, and the result comes back truncated toward zero.
    // The runtime witness is `probes/l86.HC`, which prints `8 64 512 1 0`, `-8 4 7`,
    // `81 1024` and the float line like gcc, and exits 8.
    let a = asm("U0 Main()\n{\n  I64 r = 2`3;\n  \"%d\\n\", r;\n}\n");
    assert!(a.contains("call pow"), "{}", a);
    assert!(a.contains("cvtsi2sd xmm0, rax"), "{}", a);
    assert!(a.contains("cvttsd2si rax, xmm0"), "{}", a);
    // The call keeps rsp sixteen-byte aligned: the left side of the sum is on the
    // stack when the power runs, so the call needs a pad word of its own.
    let b = asm("U0 Main()\n{\n  I64 x = 1;\n  I64 r = x + (2`3);\n  \"%d\\n\", r;\n}\n");
    let call = b.find("call pow").expect("no pow");
    assert!(b[..call].contains("sub rsp, 8"), "{}", b);
    assert!(b[call..].contains("add rsp, 8"), "{}", b);
}

#[test]
fn an_asm_block_reads_and_writes_memory() {
    // Stage two: an operand may be `[rax]`, `[rax+rdx]`, `disp[base]` in TempleOS's order
    // (`16[RSP]`, `-8[RBP]`), `&name` for an address, and a size keyword (`U64`, `DWORD`)
    // which becomes `qword ptr` and the like. The runtime witness is `probes/l88.HC`,
    // which writes through `&g` and reads it back, printing 8 and exiting 8 like its C
    // twin.
    let a = asm("I64 g;\nI64 setg()\n{\n  asm {\n    MOV RAX,&g;\n    MOV U64 [RAX],7;\n    MOV RBX,U64 0[RAX];\n    ADD RBX,1;\n    MOV U64 -8[RBP],RBX;\n    MOV RCX,U32 [RAX+RDX];\n  }\n  return g;\n}\n");
    let body = &a[a.find("setg:").expect("no setg")..];
    assert!(body.contains("mov rax, offset g"), "{}", a);
    assert!(body.contains("mov qword ptr [rax], 7"), "{}", a);
    assert!(body.contains("mov rbx, qword ptr [rax+0]"), "{}", a);
    assert!(!body.contains("[rbp+-"), "{}", a);
    // `-8[RBP]` is TempleOS's order; GNU as wants the displacement after the base.
    assert!(body.contains("mov qword ptr [rbp-8], rbx"), "{}", a);
    assert!(body.contains("mov rcx, dword ptr [rax+rdx]"), "{}", a);
}

#[test]
fn an_asm_block_names_its_own_labels() {
    // A label inside a block - `TOP::` - becomes a label of that block's own, and a jump
    // reaches it. The label and the instruction after it share a line up to the next `;`,
    // which is why the label comes off the front instead of ending the line: dropping the
    // rest of it silently lost the first instruction of the loop body, and the runtime
    // probe `probes/l89.HC` is what caught that. It counts to three in an asm loop and
    // prints `a=3 g=3` twice, exit 0, like its C twin.
    let a = asm("I64 g;\nI64 loop3()\n{\n  asm {\n    MOV RAX,&g;\n    MOV U64 [RAX],0;\nTOP::\n    MOV RBX,U64 [RAX];\n    ADD RBX,1;\n    MOV U64 [RAX],RBX;\n    CMP RBX,3;\n    JL TOP;\n  }\n  return g;\n}\n");
    let body = &a[a.find("loop3:").expect("no loop3")..];
    assert!(body.contains(".Lasm1_TOP:"), "{}", a);
    assert!(body.contains("jl .Lasm1_TOP"), "{}", a);
    // The instruction that shared the label's line is still there.
    assert!(body.contains("mov rbx, qword ptr [rax]"), "{}", a);
    assert!(body.contains("add rbx, 1"), "{}", a);
}

#[test]
fn an_asm_block_writes_its_instructions() {
    // Stage one of the assembler: `asm { MOV RAX,5; ADD RAX,RBX; }` emits the
    // instructions as written, in the Intel syntax the file already uses, so GNU as
    // reads them. Anything outside the subset is refused by name - here a write to rsp,
    // which would destroy the frame this backend builds.
    let a = asm("U0 Main()\n{\n  asm {\n    MOV RAX,5;\n    ADD RAX,RBX;\n    PUSH RAX;\n    POP RCX;\n    NOP;\n  }\n  \"%d\\n\", 1;\n}\n");
    let main = &a[a.find("Main:").expect("no Main")..];
    for line in ["mov rax, 5", "add rax, rbx", "push rax", "pop rcx", "nop"] {
        assert!(main.contains(line), "missing `{}` in {}", line, a);
    }
    // A write to the frame pointer is refused, not emitted.
    let (_, errs) = compile(&program("U0 Main()\n{\n  asm { MOV RSP,5; }\n}\n"));
    assert!(
        errs.iter().any(|e| e.message.contains("frame lives there")),
        "{:?}",
        errs
    );
}

#[test]
fn an_asm_block_names_a_class_field() {
    // Stage four: a class field in an operand is the field's offset, which is how the
    // corpus writes a struct access in asm - `MOV RAX,U64 CTask.rip[RSI]` in
    // `Compiler/CMisc.HC`, `MOV AX,CGDT.ds` in `Kernel/KStart32.HC`. The offset comes
    // from the layout this backend already computed, so the asm and the C agree about
    // it. The runtime witness is `probes/l90.HC`, which reads a field through the
    // offset, prints that offset, the distance between two fields, a nested field and a
    // global's field through `[&name]`; its C twin prints the same line from `offsetof`.
    let a = asm("class CFoo\n{\n  I64 a, b, c;\n};\nCFoo gfoo;\nI64 f()\n{\n  asm {\n    MOV RAX,&gfoo;\n    MOV RBX,U64 CFoo.b[RAX];\n    MOV RCX,CFoo.c-CFoo.b;\n    MOV RDX,[&gfoo.b];\n  }\n  return gfoo.a;\n}\n");
    let body = &a[a.find("f:").expect("no f")..];
    assert!(body.contains("mov rbx, qword ptr [rax+8]"), "{}", a);
    // `CMemUsed.size-CMemUsed.start[RBX]` is the distance between two fields, and GNU as
    // reads the difference as the constant it is.
    assert!(body.contains("mov rcx, 16-8"), "{}", a);
    assert!(body.contains("mov rdx, [gfoo+8]"), "{}", a);
    // A field the class does not have is refused, not guessed at.
    let (_, errs) = compile(&program("class CFoo\n{\n  I64 a;\n};\nCFoo gfoo;\nI64 f()\n{\n  asm { MOV RAX,CFoo.nope; }\n  return gfoo.a;\n}\n"));
    assert!(
        errs.iter().any(|e| e.message.contains("has no field `nope`")),
        "{:?}",
        errs
    );
}

#[test]
fn an_asm_block_overrides_the_segment() {
    // Stage five: `MOV RSI,FS:CTask.addr[RSI]` in `Compiler/CMisc.HC` and
    // `PUSH U64 GS:CCPU.addr[RAX]` in `Kernel/KInts.HC` - the corpus writes the override
    // before the size keyword and after it - become the `fs:`/`gs:` prefix GNU as wants
    // inside the memory operand. A segment on an operand that does not read memory is
    // refused: the prefix would say nothing, and this backend does not write an
    // instruction whose parts do nothing. `probes/l91.HC` has the same operands in a
    // program that assembles, links and prints `plain=41` like its C twin; the two
    // segment functions are not called, because with no base of our own to set a `gs:`
    // or `fs:` access faults in a user-space program, so what that probe proves is the
    // operand text, not the access.
    let a = asm("class CBox\n{\n  I64 a, b;\n};\nCBox gbox;\nI64 f()\n{\n  asm {\n    MOV RDI,U64 GS:CBox.b[RAX];\n    PUSH U64 FS:CBox.a[RAX];\n    MOV U32 FS:[0],7;\n  }\n  return gbox.a;\n}\n");
    let body = &a[a.find("f:").expect("no f")..];
    assert!(body.contains("mov rdi, qword ptr gs:[rax+8]"), "{}", a);
    assert!(body.contains("push qword ptr fs:[rax+0]"), "{}", a);
    assert!(body.contains("mov dword ptr fs:[0], 7"), "{}", a);
    let (_, errs) = compile(&program("I64 f()\n{\n  asm { MOV RAX,FS:RDX; }\n  return 0;\n}\n"));
    assert!(!errs.is_empty(), "a segment on a register was not refused: {:?}", errs);
}

#[test]
fn an_asm_block_takes_one_instruction_per_line() {
    // The lexer drops newlines, so a block written the corpus's way - one instruction per
    // line and no `;` anywhere - used to arrive as a single statement, whose second word
    // looked like an operand of the first. The line now comes from the tokens' own
    // positions, and a line ending in a comma carries on, which is how the corpus writes
    // the 23 operand lists it wraps. `probes/l92.HC` has no `;` in its block at all and
    // prints `work=166 shift1=12` like its C twin.
    let a = asm("I64 g;\nI64 f()\n{\n  asm {\n    MOV RAX,&g\n    MOV U64 [RAX],6\n    IMUL RAX,RAX\n    SHL1 RAX\n    LOCK\n    INC U64 [RAX]\n  }\n  return g;\n}\n");
    let body = &a[a.find("f:").expect("no f")..];
    assert!(body.contains("mov qword ptr [rax], 6"), "{}", a);
    assert!(body.contains("imul rax, rax"), "{}", a);
    // `SHL1` is the shift by one with the count left out, and `LOCK` is a line of its own
    // that GNU as applies to the instruction after it.
    assert!(body.contains("shl rax, 1"), "{}", a);
    assert!(body.contains("  lock\n"), "{}", a);
    assert!(body.contains("inc qword ptr [rax]"), "{}", a);
    // The flags push is written `PUSHFD` and the table gives it the 32-bit operand size,
    // which in long mode is a 16-bit push: this backend will not guess which is meant.
    let (_, errs) = compile(&program("I64 f()\n{\n  asm { PUSHFD; }\n  return 0;\n}\n"));
    assert!(
        errs.iter().any(|e| e.message.contains("will not guess")),
        "{:?}",
        errs
    );
}

#[test]
fn an_asm_block_names_its_labels_with_numbers() {
    // The corpus writes its local labels as `@@05:` and `@@10:`, which reach the backend as
    // three tokens before the colon - `@`, `@`, `05` - because `@` is not a name character,
    // and jumps to them by the same name. 419 of the corpus's asm lines start with a label.
    // A name may be defined more than once in a block, and a jump reaches the next
    // definition after it; the corpus writes its loops that way.
    // `probes/l93.HC` counts to four and back down through two of these labels and prints
    // `loop4=4 countdown=6` like its C twin.
    let a = asm("I64 g;\nI64 f()\n{\n  asm {\n    MOV RAX,&g\n    MOV U64 [RAX],0\n@@05:\n    INC U64 [RAX]\n    CMP U64 [RAX],4\n    JL @@05\n  }\n  return g;\n}\n");
    let body = &a[a.find("f:").expect("no f")..];
    assert!(body.contains(".Lasm1_05:"), "{}", a);
    assert!(body.contains("jl .Lasm1_05"), "{}", a);
    // A name may be defined more than once in one block: `Adam/Gr/GrAsm.HC` writes `@@05:`
    // twice in the same block, and each jump reaches the next definition after it.
    let a = asm("I64 g;\nI64 f()\n{\n  asm {\n    MOV RAX,&g\n@@05:\n    MOV U64 [RAX],3\n    JMP @@05\n@@05:\n    MOV U64 [RAX],4\n  }\n  return g;\n}\n");
    let body = &a[a.find("f:").expect("no f")..];
    assert!(body.contains(".Lasm1_05:"), "{}", a);
    assert!(body.contains(".Lasm2_05:"), "{}", a);
    assert!(body.contains("jmp .Lasm2_05"), "{}", a);
}

#[test]
fn an_asm_block_writes_data_into_the_stream() {
    // A data directive puts bytes in the middle of a function, which is how the corpus
    // keeps a table next to the code that reads it: `DU32 0x00027D00,0,0` is a row of
    // constants, `DU8 "text",0` a string, `DU8 256 DUP(0)` a zero fill. The string's bytes
    // are written out rather than passed to `.ascii`, so the escapes cannot be read two
    // ways. `probes/l95.HC` jumps over a table of every width and prints `table=5 field=8`
    // like its C twin.
    let a = asm("class CBox\n{\n  I64 a, b;\n};\nCBox gbox;\nI64 f()\n{\n  asm {\n    JMP AFTER\nTAB::\n    DU32 0x00027D00,0\n    DU8 \"hi\",0\n    DU8 3 DUP(0)\n    DU16 0x1234\n    DU64 1\nAFTER::\n    NOP\n  }\n  return 0;\n}\n");
    let body = &a[a.find("f:").expect("no f")..];
    assert!(body.contains(".long 0x00027D00"), "{}", a);
    assert!(body.contains(".long 0"), "{}", a);
    assert!(body.contains(".byte 104,105"), "{}", a);
    assert!(body.contains(".zero 3"), "{}", a);
    assert!(body.contains(".word 0x1234"), "{}", a);
    assert!(body.contains(".quad 1"), "{}", a);
    assert!(body.contains("jmp .Lasm2_AFTER"), "{}", a);
    // A class field in a data directive is the field's offset, and a string in anything
    // wider than a byte has no meaning here.
    let a = asm("class CBox\n{\n  I64 a, b;\n};\nCBox gbox;\nI64 f()\n{\n  asm {\n    DU32 CBox.b-CBox.a\n  }\n  return 0;\n}\n");
    assert!(a.contains(".long 8-0"), "{}", a);
    let (_, errs) = compile(&program("I64 f()\n{\n  asm { DU32 \"hi\"; }\n  return 0;\n}\n"));
    assert!(!errs.is_empty(), "a string in DU32 was not refused: {:?}", errs);
}

#[test]
fn a_naked_function_is_one_asm_block_that_builds_a_frame() {
    // A body that is solely one asm block and that builds its own frame - `PUSH RBP`, then
    // `MOV RBP,RSP`, and a `POP RBP` after it - is written without a prologue or an
    // epilogue of this backend's. With one, the stack would be eight bytes off and the
    // block's own return would go into the frame pointer it just popped.
    // `probes/l96.HC` calls such a function with one argument, reads it from rdi and
    // prints `v=42 g=42` like its C twin.
    let a = asm("I64 g;\nI64 f(I64 a)\n{\n  asm {\n    PUSH RBP\n    MOV RBP,RSP\n    MOV RAX,RDI\n    ADD RAX,7\n    POP RBP\n    RET\n  }\n}\n");
    let body = &a[a.find("f:").expect("no f")..];
    assert!(body.contains("  push rbp\n  mov rbp, rsp\n  mov rax, rdi\n"), "{}", a);
    assert!(!body.contains("leave"), "a naked function got an epilogue: {}", a);
    // A block that moves the stack some other way is not a frame and stays refused.
    let (_, errs) = compile(&program("I64 f()\n{\n  asm { MOV RSP,5; }\n}\n"));
    assert!(
        errs.iter().any(|e| e.message.contains("frame lives there")),
        "{:?}",
        errs
    );
    // `RET1 N` drops N bytes of arguments. That works only when N is eight bytes for every
    // parameter the function declares, because that is exactly what its callers push; a
    // return that took off more or less would cut the caller's frame.
    let (_, errs) = compile(&program("I64 f(I64 a)\n{\n  asm {\n    PUSH RBP\n    MOV RBP,RSP\n    MOV RAX,RDI\n    POP RBP\n    RET1 16\n  }\n}\n"));
    assert!(
        errs.iter().any(|e| e.message.contains("pop nothing")),
        "{:?}",
        errs
    );
}

#[test]
fn a_callee_that_drops_its_arguments_gets_them_on_the_stack() {
    // A naked function that ends in `RET1 N` with N = eight bytes per parameter is the
    // convention TempleOS's own compiler uses (`Ff_RET1`/`Ff_ARGPOP`, and
    // `Compiler/PrsExp.HC:572-584` pops in the caller only when the callee lacks them):
    // the caller pushes the arguments - last one first, so the first lands at `rbp+16`,
    // which is `SF_ARG1` - the callee's return drops them, and the caller releases only
    // its own alignment pad. `probes/l97.HC` calls a three-argument and a two-argument
    // callee, keeps a local across both calls, and prints `x=6 y=30 g=6 keep=111` like its
    // C twin.
    let a = asm("I64 g;\nI64 add2(I64 a, I64 b)\n{\n  asm {\n    PUSH RBP\n    MOV RBP,RSP\n    MOV RAX,SF_ARG1[RBP]\n    ADD RAX,SF_ARG2[RBP]\n    POP RBP\n    RET1 16\n  }\n}\nI64 f()\n{\n  return add2(10,20);\n}\n");
    let body = &a[a.find("f:").expect("no f")..];
    assert!(body.contains("mov rax, 20"), "{}", a);
    assert!(body.contains("push rax\n  mov rax, 10\n  push rax\n  call add2"), "{}", a);
    // The callee reads its arguments where the header puts them.
    let callee = &a[a.find("add2:").expect("no add2")..];
    assert!(callee.contains("mov rax, [rbp+16]"), "{}", a);
    assert!(callee.contains("add rax, [rbp+24]"), "{}", a);
    assert!(callee.contains("ret 16"), "{}", a);
}

#[test]
fn the_address_of_an_argument_dropping_callee_is_refused() {
    // A call through a pointer has no callee at the call site to know the convention from:
    // it would put the arguments in registers while the callee's `RET1 N` took N bytes off
    // a frame they were never put on. So the name may not become an address at all, which
    // is the one place that keeps such a call from existing.
    let src = "I64 add2(I64 a, I64 b)\n{\n  asm {\n    PUSH RBP\n    MOV RBP,RSP\n    MOV RAX,SF_ARG1[RBP]\n    ADD RAX,SF_ARG2[RBP]\n    POP RBP\n    RET1 16\n  }\n}\nI64 (*fp)(I64,I64);\nI64 f()\n{\n  fp = &add2;\n  return fp(4,5);\n}\n";
    let (_, errs) = compile(&program(src));
    assert!(
        errs.iter().any(|e| e.message.contains("drops its own arguments")),
        "{:?}",
        errs
    );
}

#[test]
fn a_toplevel_asm_block_exports_its_labels() {
    // The corpus writes a whole assembly-only file as one `asm { }` at file scope whose
    // labels are the routines themselves - `Adam/Gr/GrAsm.HC` is 398 lines of that - so a
    // top-level block is emitted where it stands, with no frame of this backend's around
    // it, and its labels keep their names and are exported. Inside a function a label is
    // that block's own and is renamed; here the name is the symbol.
    // `probes/l98.HC` calls such a routine with two arguments and prints
    // `x=9 g=9 keep=111` like its C twin.
    let a = asm("asm {\nAdd3::\n  PUSH RBP\n  MOV RBP,RSP\n  MOV RAX,SF_ARG1[RBP]\n  ADD RAX,SF_ARG2[RBP]\n  POP RBP\n  RET1 16\n}\n_extern Add3 I64 Add3(I64 a, I64 b);\nI64 f()\n{\n  return Add3(4,5);\n}\n");
    assert!(a.contains(".globl Add3\nAdd3:"), "{}", a);
    assert!(a.contains("ret 16"), "{}", a);
    assert!(!a.contains("__toplevel:"), "the block went into a function: {}", a);
    let body = &a[a.find("f:").expect("no f")..];
    assert!(body.contains("call Add3"), "{}", a);
}
