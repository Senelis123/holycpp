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
fn a_class_in_a_parent_directory_is_the_one_a_subdirectory_means() {
    // `Apps/ToTheFront/AIs/Human.HC` uses the `Unit` of
    // `Apps/ToTheFront/TTFGlbls.HC`, and the tree also has a `Unit` in
    // `Demo/Games/TreeCheckers.HC` with other fields. Asking only for the same
    // directory left the subdirectory with the checkers `Unit` and reported every
    // field of the app's one as missing.
    let mut near = program("class Unit\n{\n  I64 row;\n  I64 col;\n};\n");
    tag(&mut near.items, "Apps/ToTheFront/TTFGlbls.HC");
    let mut far = program("class Unit\n{\n  I64 x;\n};\n");
    tag(&mut far.items, "Demo/Games/TreeCheckers.HC");
    let mut user = program("U0 F()\n{\n  Unit *u;\n  u->row=1;\n}\n");
    tag(&mut user.items, "Apps/ToTheFront/AIs/Human.HC");
    let mut merged = Program {
        items: Vec::new(),
        fn_sigs: Default::default(),
    };
    merged.items.extend(near.items);
    merged.items.extend(far.items);
    merged.items.extend(user.items);
    let (_, errors) = check(&merged);
    assert!(errors.is_empty(), "{:?}", errors);
}

#[test]
fn a_function_in_a_parent_directory_sets_the_arity_a_subdirectory_calls_with() {
    // `UnitFind(I64 row,I64 col)` is in `Apps/ToTheFront/TTFLib.HC` and a
    // three-argument `UnitFind` is in `Demo/Games/TreeCheckers.HC`. The calls in
    // `Apps/ToTheFront/AIs/Human.HC` are the two-argument one.
    let mut near = program("Unit *UnitFind(I64 row,I64 col)\n{\n  return NULL;\n}\n");
    tag(&mut near.items, "Apps/ToTheFront/TTFLib.HC");
    let mut far = program("Unit *UnitFind(I64 x,I64 y,I64 player)\n{\n  return NULL;\n}\n");
    tag(&mut far.items, "Demo/Games/TreeCheckers.HC");
    let mut user = program("U0 F()\n{\n  UnitFind(1,2);\n}\n");
    tag(&mut user.items, "Apps/ToTheFront/AIs/Human.HC");
    let mut merged = Program {
        items: Vec::new(),
        fn_sigs: Default::default(),
    };
    merged.items.extend(near.items);
    merged.items.extend(far.items);
    merged.items.extend(user.items);
    let (_, errors) = check(&merged);
    assert!(errors.is_empty(), "{:?}", errors);
}

#[test]
fn a_kernel_global_is_seen_by_a_file_that_includes_nothing() {
    // `Demo/Games/CharDemo.HC` uses `text.font` and includes nothing at all: the
    // kernel's `CTextGlbls text` is in every program because TempleOS compiles a
    // program inside the running system. `Demo/Games/Maze.HC` declares a
    // `U32 text[TEXT_ROWS][TEXT_COLS]` in the same directory, and the
    // nearest-directory rule alone picked that one.
    let mut kernel = program(
        "union U32\n{\n  U8i u8[4];\n};\nclass CTextGlbls\n{\n  U8 *font;\n};\nCTextGlbls text;\n",
    );
    tag(&mut kernel.items, "Kernel/KGlbls.HC");
    let mut maze = program("U32 text[4][8];\n");
    tag(&mut maze.items, "Demo/Games/Maze.HC");
    let mut user = program("U8 *old_font=text.font;\n");
    tag(&mut user.items, "Demo/Games/CharDemo.HC");
    let mut merged = Program {
        items: Vec::new(),
        fn_sigs: Default::default(),
    };
    merged.items.extend(kernel.items);
    merged.items.extend(maze.items);
    merged.items.extend(user.items);
    let (_, errors) = check(&merged);
    assert!(errors.is_empty(), "{:?}", errors);
}

#[test]
fn a_field_offset_is_a_builtin_and_not_an_unknown_name() {
    // `offset(CDocBin.end)` is how the corpus asks for a field's byte offset: the
    // argument names a class and a field, not a value. Counting `offset` and the
    // class name as unresolved put 547 uses into the tree's unknown-name count.
    let (stats, errors) = check(&program(
        "class CDocBin\n{\n  I64 start;\n  I64 end;\n};\nU0 F()\n{\n  I64 i=offset(CDocBin.end);\n}\n",
    ));
    assert!(errors.is_empty(), "{:?}", errors);
    assert_eq!(stats.unresolved_names, 0, "{:?}", stats.unresolved);
}

#[test]
fn a_field_offset_names_a_field_the_class_does_not_have() {
    let (_, errors) = check(&program(
        "class CDocBin\n{\n  I64 start;\n};\nU0 F()\n{\n  I64 i=offset(CDocBin.end);\n}\n",
    ));
    assert_eq!(errors.len(), 1, "{:?}", errors);
    assert!(errors[0].message.contains("has no field end"), "{:?}", errors);
}

#[test]
fn the_unresolved_names_are_recorded_not_just_counted() {
    // A count says how much is missing; the names say whether the front end dropped
    // something or the definition is simply not in the tree.
    let (stats, errors) = check(&program("U0 F()\n{\n  Nowhere(1);\n}\n"));
    assert!(errors.is_empty(), "{:?}", errors);
    assert_eq!(stats.unresolved_names, 1);
    assert_eq!(stats.unresolved.get("Nowhere").copied(), Some(1));
}

#[test]
fn a_field_on_a_class_whose_parent_is_missing_is_counted_not_failed() {
    // `class MyMass:CMass` is real corpus code (Apps/Span/Span.HH, Demo/Games). CMass
    // lives in a kernel header that file does not include, so the inherited fields are
    // not in this compilation; TempleOS compiles with the kernel loaded, so `next` is
    // there. The miss proves nothing, so it is counted like any other name from a
    // header that was not included.
    let (stats, errors) = check(&program(
        "class MyMass:CMass\n{\n  I64 own;\n}\nU0 F()\n{\n  MyMass m;\n  m.next;\n}\n",
    ));
    assert!(errors.is_empty(), "{:?}", errors);
    assert_eq!(stats.unresolved.get("MyMass.next").copied(), Some(1));
}

#[test]
fn a_field_no_known_class_has_is_still_reported() {
    let (_, errors) = check(&program(
        "class Base\n{\n  I64 a;\n}\nclass Derived:Base\n{\n  I64 b;\n}\nU0 F()\n{\n  Derived d;\n  d.a;\n  d.c;\n}\n",
    ));
    assert_eq!(errors.len(), 1, "{:?}", errors);
    assert!(
        errors[0].message.contains("Derived has no field c"),
        "{:?}",
        errors
    );
}

#[test]
fn an_offset_of_a_field_inherited_from_a_missing_parent_is_not_an_error() {
    let (_, errors) = check(&program(
        "class MyMass:CMass\n{\n  I64 own;\n};\nU0 F()\n{\n  I64 i=offset(MyMass.next);\n}\n",
    ));
    assert!(errors.is_empty(), "{:?}", errors);
}

#[test]
fn the_kernel_global_wins_however_the_tree_is_named_on_the_command_line() {
    // `CTextGlbls text;` is in `Kernel/KGlbls.HC` and `U32 text[...]` is in
    // `Demo/Games/Maze.HC`; `Demo/Games/CharDemo.HC` uses `text.font`. The kernel's
    // global is the one every program sees, so it wins. With the tree named by an
    // absolute path the old check (`starts_with("Kernel/")`) never matched, the
    // neighbour won, and `text.font` came out as `U32 has no field font`.
    let mut kernel = program("class CTextGlbls\n{\n  U8 *font;\n};\nCTextGlbls text;\n");
    tag(&mut kernel.items, "/srv/TempleOSCD/Kernel/KGlbls.HC");
    let mut neighbour = program("U32 text[4];\n");
    tag(&mut neighbour.items, "/srv/TempleOSCD/Demo/Games/Maze.HC");
    let mut user = program("U0 F()\n{\n  text.font=0;\n}\n");
    tag(&mut user.items, "/srv/TempleOSCD/Demo/Games/CharDemo.HC");
    let mut merged = Program {
        items: Vec::new(),
        fn_sigs: Default::default(),
    };
    merged.items.extend(kernel.items);
    merged.items.extend(neighbour.items);
    merged.items.extend(user.items);
    let (_, errors) = check(&merged);
    assert!(errors.is_empty(), "{:?}", errors);
}

#[test]
fn a_call_through_a_local_function_pointer_is_checked() {
    // `examples/abi/calls.HC`: `F64 (*fp)(F64)=Twice;` then `fp(1.5)`. The variable
    // read as "not a function", and ten of the project's own examples stopped there.
    let e = errors(
        "F64 Twice(F64 x);\nU0 F()\n{\n  F64 (*fp)(F64)=Twice;\n  \"ind=%f\\n\", fp(1.5);\n}\n",
    );
    assert!(e.is_empty(), "{:?}", e);
}

#[test]
fn a_call_through_a_function_pointer_with_the_wrong_count_is_reported() {
    let e = errors(
        "F64 Twice(F64 x);\nU0 F()\n{\n  F64 (*fp)(F64)=Twice;\n  fp(1.5,2.5);\n}\n",
    );
    assert_eq!(e.len(), 1, "{:?}", e);
    assert!(e[0].contains("fp takes 1 arguments"), "{:?}", e);
}

#[test]
fn the_declaration_that_carries_the_defaults_answers_the_call() {
    // `examples/defaultlater.HC`: the prototype writes the defaults, the body does
    // not, and `Add(0)` has to be a call with one argument.
    let e = errors(
        "I64 Add(I64 a,I64 b=40,I64 c=2);\nI64 Add(I64 a,I64 b,I64 c)\n{\n  return a+b+c;\n}\nI64 main()\n{\n  return Add(0);\n}\n",
    );
    assert!(e.is_empty(), "{:?}", e);
}

#[test]
fn a_local_function_pointer_shadows_a_global_of_the_same_name() {
    // A global `fp` in another file must not answer a call meant for the local.
    let mut other = program("I64 fp;\n");
    tag(&mut other.items, "Other.HC");
    let mut user = program("U0 F()\n{\n  F64 (*fp)(F64);\n  fp(1.5);\n}\n");
    tag(&mut user.items, "User.HC");
    let mut merged = Program {
        items: Vec::new(),
        fn_sigs: Default::default(),
    };
    merged.fn_sigs.absorb(&other.fn_sigs);
    merged.fn_sigs.absorb(&user.fn_sigs);
    merged.items.extend(other.items);
    merged.items.extend(user.items);
    let (_, errors) = check(&merged);
    assert!(errors.is_empty(), "{:?}", errors);
}

#[test]
fn a_union_tag_named_after_a_builtin_is_not_a_class() {
    // `Kernel/KernelA.HH` writes `U32i union U32 { ... };` for every width: a global
    // variable of an anonymous union whose tag reuses the builtin's name. Read as
    // `class U32`, it answered member access on a plain `U32` value, and
    // `text.font` on a `U32 text[...]` array came out as `U32 has no field font`.
    let (stats, errors) = check(&program(
        "U32i union U32\n{\n  I64 u32;\n};\nU32 text[4];\nU0 F()\n{\n  text.font=0;\n}\n",
    ));
    assert!(errors.is_empty(), "{:?}", errors);
    assert_eq!(stats.members_checked, 0, "no member of a builtin is checked");
}

#[test]
fn a_class_can_still_be_named_like_a_typedef() {
    // The guard is the builtin list, not "any name that looks like a type": a class
    // with an ordinary name still answers member access.
    let (stats, errors) = check(&program(
        "class CTextGlbls\n{\n  U8 *font;\n};\nCTextGlbls text;\nU0 F()\n{\n  text.font=0;\n}\n",
    ));
    assert!(errors.is_empty(), "{:?}", errors);
    assert_eq!(stats.members_checked, 1);
}

#[test]
fn a_strict_argument_type_check_would_flag_these_and_is_not_an_error() {
    // Counted, never reported: the corpus answers thousands of these and every sample
    // is a TempleOS idiom - a class whose first field is another class passed as that
    // class, or a class pointer where `U8 *` is expected.
    let (stats, errors) = check(&program(
        "class CInner\n{\n  I64 a;\n};\nclass COuter\n{\n  CInner inner;\n};\nU0 Takes(CInner *p)\n{\n}\nU0 F()\n{\n  COuter *o;\n  Takes(o);\n}\n",
    ));
    assert!(errors.is_empty(), "{:?}", errors);
    assert_eq!(stats.strict_types[0], 1, "{:?}", stats.strict_types);
}

#[test]
fn a_call_through_a_typedef_named_pointer_is_checked() {
    // `typedef F64 (*Fp)(F64);` then `Fp fp=Twice; fp(1.5);`: the signature is found
    // through the typedef, so the call checks its arguments like any other.
    let e = errors(
        "typedef F64 (*Fp)(F64);\nF64 Twice(F64 x);\nU0 F()\n{\n  Fp fp=Twice;\n  fp(1.5);\n}\n",
    );
    assert!(e.is_empty(), "{:?}", e);
}

#[test]
fn a_call_through_a_typedef_named_pointer_with_the_wrong_count_is_reported() {
    let e = errors(
        "typedef F64 (*Fp)(F64);\nF64 Twice(F64 x);\nU0 F()\n{\n  Fp fp=Twice;\n  fp(1.5,2.5);\n}\n",
    );
    assert_eq!(e.len(), 1, "{:?}", e);
    assert!(e[0].contains("fp takes 1 arguments"), "{:?}", e);
}
