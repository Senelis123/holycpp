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

#[test]
fn a_function_pointer_declarator_keeps_its_name() {
    // `U0 (*fp_old_final_scrn_update)(CDC *dc);` from FileMgr.HC: the name sits
    // inside the parens and the signature follows them.
    let items = items("U0 (*fp_old)(CDC *dc);\n");
    match &items[0] {
        Item::Decl(d) => {
            assert_eq!(d.name, "fp_old");
            assert_eq!(d.ty.pointers, 1);
        }
        other => panic!("expected a declaration, got {:?}", other),
    }
}

#[test]
fn a_register_attribute_before_the_name_is_skipped() {
    // `U8 reg *dst,*src;` and `I64 reg RSI *p;` name the registers they want the
    // value in, in the place the declarator name usually goes.
    let items = items("U0 F()\n{\n  U8 reg *dst,*src;\n  I64 reg RSI *p;\n}\n");
    let Item::Function(f) = &items[0] else {
        panic!("expected a function");
    };
    let Some(Stmt::Block(body)) = &f.body else {
        panic!("expected a block");
    };
    // A second declarator in one statement is folded into a nested block, so the
    // names have to be collected through it.
    fn names(stmts: &[Stmt], out: &mut Vec<String>) {
        for stmt in stmts {
            match stmt {
                Stmt::Decl(d) => out.push(d.name.clone()),
                Stmt::Block(inner) => names(inner, out),
                _ => {}
            }
        }
    }
    let mut found = Vec::new();
    names(body, &mut found);
    assert_eq!(found, vec!["dst", "src", "p"]);
}

#[test]
fn sizeof_accepts_a_type_this_file_never_declares() {
    // `CAlloc(mp_cnt*sizeof(CTask *))`: the type lives in a header the file does
    // not include, and sizeof still has to read it as a type.
    let items = items("U0 F()\n{\n  I64 n=sizeof(CTask *);\n}\n");
    let Item::Function(f) = &items[0] else {
        panic!("expected a function");
    };
    assert!(matches!(f.body, Some(Stmt::Block(_))));
}

#[test]
fn a_case_with_no_value_is_not_the_default_arm() {
    // This test used to assert the opposite, which was the bug written down: HolyC
    // makes `case:` one more than the case before it, and `default:` is the only
    // default arm. `Demo/NullCase.HC` is the file that says so.
    let items = items("U0 F(I64 x)\n{\n  switch [x] { case 1: break; case: break; default: break; }\n}\n");
    let Item::Function(f) = &items[0] else {
        panic!("expected a function");
    };
    let Some(Stmt::Block(body)) = &f.body else {
        panic!("expected a block");
    };
    let Some(Stmt::Switch { body, .. }) = body.first() else {
        panic!("expected a switch");
    };
    let Stmt::Block(arms) = body.as_ref() else {
        panic!("expected switch arms");
    };
    assert!(arms.iter().any(|a| matches!(a, Stmt::CaseAuto)));
    assert_eq!(
        arms.iter().filter(|a| matches!(a, Stmt::Default)).count(),
        1,
        "only `default:` is the default arm: {:?}",
        arms.len()
    );
}

#[test]
fn a_define_continued_with_a_backslash_stays_one_directive() {
    let items = items("#define HAND_SQR_OFFSET \\\n\t(HAND_X*HAND_X+30*HAND_Y)\nU0 F()\n{\n}\n");
    assert_eq!(items.len(), 2);
    assert!(matches!(&items[0], Item::Directive { name, .. } if name == "define"));
}

#[test]
fn an_assembly_operand_line_is_a_statement_of_its_own() {
    // `MOV U64 [RSI],R13` is not an expression. Before this, the mnemonic glued
    // itself to the line after it and the whole function stopped parsing.
    let items = items("U0 F()\n{\n  MOV\tU64 [RSI],R13\n  ADD\tRSI,R12\n  CLI\n  x=1;\n}\n");
    let Item::Function(f) = &items[0] else {
        panic!("expected a function");
    };
    assert!(matches!(f.body, Some(Stmt::Block(_))));
    assert_eq!(errors("U0 F()\n{\n  MOV\tU64 [RSI],R13\n}\n"), 0);
}

#[test]
fn two_macro_names_join_but_two_statements_do_not() {
    // `Del(TOS_DIR BOOT_DIR "/OldMBR.BIN.C")` is one argument: macros that expand
    // to strings. `PAUSE` then `task->win_left--` is two statements, and reading
    // them as one print broke every function with a bare asm mnemonic in it.
    assert_eq!(
        errors("U0 F()\n{\n  Del(TOS_DIR BOOT_DIR \"/OldMBR.BIN.C\");\n}\n"),
        0
    );
    assert_eq!(
        errors("U0 F(CTask *task)\n{\n  PUSHFD\n  CLI\n  task->win_left--;\n}\n"),
        0
    );
}

#[test]
fn a_field_can_carry_a_format_word_and_a_default() {
    // `I64 age print_str "%2d" dft_val 38;` and `I64 rank print_str "%1d" dft_val 6/2 output_fun &RankOut;`
    // from ClassMeta.HC.
    let items = items(
        "class T\n{\n  I64 age print_str \"%2d\" dft_val 38;\n  I64 rank print_str \"%1d\" dft_val 6/2 output_fun &RankOut;\n  Bool pop_up format \"$$CB$$\";\n};\n",
    );
    let Item::Class(c) = &items[0] else {
        panic!("expected a class");
    };
    assert_eq!(c.fields.len(), 3);
    assert!(c.fields[0].init.is_some());
    assert!(c.fields[2].init.is_none());
}

#[test]
fn a_class_may_be_named_with_a_keyword() {
    // `union U16 { ... }` and `public I64 class CDate { ... }` both appear in the
    // kernel headers, and HolyC treats the words as names.
    assert_eq!(errors("union U16\n{\n  I8 i8[2];\n};\n"), 0);
    assert_eq!(errors("public I64 class CDate\n{\n  I64 days;\n};\n"), 0);
}

#[test]
fn lock_takes_a_statement_with_or_without_braces() {
    // `Demo/MultiCore/Lock.HC` writes `lock` and then the statement on the next line,
    // with a comment saying braces are optional, and `Kernel/KMisc.HC` writes
    // `lock cnts.jiffies++;`. Both used to leave `lock` in the code as a name.
    let braced = items("U0 Main()\n{\n  lock cnts.jiffies++;\n}\n");
    let Item::Function(f) = &braced[0] else {
        panic!("expected a function");
    };
    let Some(Stmt::Block(body)) = &f.body else {
        panic!("expected a block");
    };
    assert_eq!(body.len(), 1, "the statement under lock must survive: {:?}", body);
    assert!(
        !matches!(&body[0], Stmt::Expr(Expr::Ident(name)) if name == "lock"),
        "`lock` must not become an expression of its own"
    );

    let blocked = items("U0 Main()\n{\n  lock\n  {\n    cnts.jiffies++;\n  }\n}\n");
    let Item::Function(f) = &blocked[0] else {
        panic!("expected a function");
    };
    let Some(Stmt::Block(body)) = &f.body else {
        panic!("expected a block");
    };
    assert_eq!(body.len(), 1);
}

#[test]
fn an_unnamed_union_with_a_declarator_becomes_a_field() {
    // `union { I64 w; } u;` names a member whose type is the unnamed union. The
    // fields belong to `u`, and the type gets a name of its own so a field read
    // through it has a layout to look the field up in.
    let items = items("class D\n{\n  I64 a;\n  union\n  {\n    I64 w;\n  } u;\n};\n");
    let mut outer = None;
    let mut nested = None;
    for item in &items {
        if let Item::Class(c) = item {
            if c.name == "D" {
                outer = Some(c);
            }
            if c.name == "D.u" {
                nested = Some(c);
            }
        }
    }
    let d = outer.expect("class D");
    let names: Vec<&str> = d.fields.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(names, vec!["a", "u"], "the union's fields belong to u, not to D");
    assert_eq!(d.fields[1].ty.base, "D.u");
    let u = nested.expect("the unnamed union type is registered as D.u");
    assert_eq!(u.fields.len(), 1);
    assert_eq!(u.fields[0].name, "w");
}

#[test]
fn a_statement_that_assigns_to_a_name_that_is_also_a_class() {
    // `I64 C;` declares a variable while `C` names a class; `C=2;` is an
    // assignment, not a declaration of type C.
    let items = items("class C\n{\n  I64 v;\n};\nI64 main()\n{\n  I64 C;\n  C=2;\n  return C+40;\n}\n");
    let mut main = None;
    for item in &items {
        if let Item::Function(f) = item {
            if f.name == "main" {
                main = Some(f);
            }
        }
    }
    let f = main.expect("main");
    let body = f.body.as_ref().expect("body");
    let stmts = match body {
        Stmt::Block(items) => items,
        other => panic!("body is not a block: {:?}", other),
    };
    assert_eq!(stmts.len(), 3, "{:?}", stmts);
    assert!(matches!(stmts[0], Stmt::Decl(_)));
    assert!(matches!(stmts[1], Stmt::Expr(_)), "the second statement is an assignment");
}

#[test]
fn a_function_can_return_a_function_pointer() {
    // `I64 (*Pick())(I64)` is a function whose return type is a pointer to a
    // function taking an I64; the trailing signature is not this compiler's business.
    let items = items("I64 Twice(I64 x)\n{\n  return x*2;\n}\nI64 (*Pick())(I64)\n{\n  return Twice;\n}\n");
    let mut pick = None;
    for item in &items {
        if let Item::Function(f) = item {
            if f.name == "Pick" {
                pick = Some(f);
            }
        }
    }
    let f = pick.expect("Pick is a function");
    assert!(f.body.is_some());
    assert_eq!(f.ret.pointers, 1, "its return type is a pointer");
}

/// A parsed program, with the signatures of the function pointers it declares.
fn program(src: &str) -> holycpp::ast::Program {
    let tokens = lex(src).expect("lex");
    let (program, errors) = parse(&tokens, src);
    assert!(errors.is_empty(), "unexpected errors: {:?}", errors);
    program
}

fn decl<'a>(program: &'a holycpp::ast::Program, name: &str) -> &'a Item {
    program
        .items
        .iter()
        .find(|i| matches!(i, Item::Decl(d) if d.name == name))
        .unwrap_or_else(|| panic!("no declaration of {}", name))
}

#[test]
fn a_function_pointer_keeps_its_parameter_types() {
    // `F64 dadd(F64,F64); F64 (*dp)(F64,F64)=dadd; dp(7,1.25)` answers 1.25 without
    // this and 8.25 with it: a call through a pointer had no parameter types, so it
    // passed 7 as an I64 where an F64 was wanted. The parser read the signature and
    // threw it away; it is kept now.
    let p = program("F64 dadd(F64 a,F64 b)\n{\n  return a+b;\n}\nF64 (*dp)(F64,F64)=dadd;\n");
    let Item::Decl(d) = decl(&p, "dp") else {
        panic!("expected a declaration");
    };
    assert_eq!(d.ty.pointers, 1);
    let sig = p.fn_sig(&d.ty).expect("the pointer keeps its signature");
    assert_eq!(sig.params.len(), 2);
    for param in &sig.params {
        assert_eq!(param.base, "F64");
        assert_eq!(param.pointers, 0);
    }
    assert!(!sig.varargs);
}

#[test]
fn a_signature_carries_a_pointer_and_a_varargs() {
    let p = program("I64 (*fp)(U8 *,I64,...);\n");
    let Item::Decl(d) = decl(&p, "fp") else {
        panic!("expected a declaration");
    };
    let sig = p.fn_sig(&d.ty).expect("the pointer keeps its signature");
    assert_eq!(sig.params.len(), 2);
    assert_eq!(sig.params[0].base, "U8");
    assert_eq!(sig.params[0].pointers, 1);
    assert!(sig.varargs);
}

#[test]
fn two_function_pointers_in_one_statement_keep_their_own_signatures() {
    // One statement, two declarators, two different signatures: the span of the
    // pointer type is the `(` of its own declarator, so they do not collide.
    let p = program("F64 (*a)(F64), (*b)(I64);\n");
    let (Item::Decl(a), Item::Decl(b)) = (decl(&p, "a"), decl(&p, "b")) else {
        panic!("expected two declarations");
    };
    assert_eq!(p.fn_sig(&a.ty).expect("a").params[0].base, "F64");
    assert_eq!(p.fn_sig(&b.ty).expect("b").params[0].base, "I64");
    assert_eq!(p.fn_sig(&a.ty).unwrap().params.len(), 1);
}

#[test]
fn a_function_pointer_parameter_keeps_its_signature() {
    // `U0 Apply(I64 (*cb)(F64))` - the parameter is a pointer, and a call through it
    // inside the body needs the F64.
    let p = program("U0 Apply(I64 (*cb)(F64))\n{\n}\n");
    let Item::Function(f) = &p.items[0] else {
        panic!("expected a function");
    };
    assert_eq!(f.params.len(), 1);
    assert_eq!(f.params[0].name, "cb");
    let sig = p.fn_sig(&f.params[0].ty).expect("the parameter keeps its signature");
    assert_eq!(sig.params.len(), 1);
    assert_eq!(sig.params[0].base, "F64");
}

#[test]
fn a_plain_pointer_has_no_signature() {
    // A name that is a pointer and not a function pointer must not answer one, or a
    // call through it would convert arguments to a signature that does not exist.
    let p = program("I64 *p;\nI64 x;\n");
    let Item::Decl(d) = decl(&p, "p") else {
        panic!("expected a declaration");
    };
    assert!(p.fn_sig(&d.ty).is_none());
    assert!(p.fn_sigs.is_empty());
}

#[test]
fn a_character_constant_is_the_character_it_names() {
    // `'\''` read as zero: stripping every trailing quote left a lone backslash.
    // Fourteen places in the mirror write that literal, and `if (c=='\'')` never
    // matched. Reported from the standard-library lane's probing.
    let items = items("I64 q='\\'';\nI64 b='\\\\';\nI64 n='\\n';\nI64 a='a';\nI64 x='\\x41';\n");
    let values: Vec<i64> = items
        .iter()
        .map(|item| match item {
            Item::Decl(d) => match &d.init {
                Some(Expr::Char(v)) => *v,
                other => panic!("expected a character constant, got {:?}", other),
            },
            other => panic!("expected a declaration, got {:?}", other),
        })
        .collect();
    assert_eq!(values, vec![39, 92, 10, 97, 65]);
}

#[test]
fn a_statement_that_is_one_string_prints_it() {
    // `"text\n";` on its own is HolyC's print statement with nothing after the
    // text. The parser left it as a bare string value, so the statement printed
    // nothing; a print is a comma expression that starts with a string.
    let items = items("U0 Main()\n{\n  \"hello\\n\";\n}\n");
    let Item::Function(f) = &items[0] else {
        panic!("expected a function");
    };
    let Some(Stmt::Block(body)) = &f.body else {
        panic!("expected a block");
    };
    match &body[0] {
        Stmt::Expr(Expr::Comma(list)) => {
            assert_eq!(list.len(), 1);
            assert!(matches!(list[0], Expr::Str(_)), "{:?}", list[0]);
        }
        other => panic!("expected a print statement, got {:?}", other),
    }
}

#[test]
fn a_varargs_function_binds_argc_and_argv() {
    // HolyC passes the extra arguments of a `...` function as a count and an array,
    // and the body reads them without declaring anything. 24 of the 507 corpus
    // files do that, so the names have to be in the tree.
    let items = items("I64 F(I64 a,...)\n{\n  return argc;\n}\n");
    let Item::Function(f) = &items[0] else {
        panic!("expected a function");
    };
    assert_eq!(f.params.len(), 1, "the source wrote one parameter");
    assert!(f.varargs);
    let names: Vec<&str> = f.implicit_params.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, vec!["argc", "argv"]);
    assert_eq!(f.implicit_params[0].ty.base, "I64");
    assert_eq!(f.implicit_params[0].ty.pointers, 0);
    assert_eq!(f.implicit_params[1].ty.base, "I64");
    assert_eq!(f.implicit_params[1].ty.pointers, 1, "argv[i] is one machine word");
}

#[test]
fn a_function_without_dots_binds_nothing_extra() {
    let items = items("I64 F(I64 a)\n{\n  return a;\n}\n");
    let Item::Function(f) = &items[0] else {
        panic!("expected a function");
    };
    assert!(f.implicit_params.is_empty());
}

#[test]
fn a_returned_function_pointer_keeps_the_signature_it_returns() {
    // `I64 (*Pick())(I64)` returns a pointer to a function taking an I64. The
    // trailing signature was skipped, so a call through `Pick()`'s result had no
    // parameter types - the same gap the declared form had.
    let p = program("I64 Twice(I64 x)\n{\n  return x*2;\n}\nI64 (*Pick())(I64)\n{\n  return Twice;\n}\n");
    let pick = p
        .items
        .iter()
        .find_map(|i| match i {
            Item::Function(f) if f.name == "Pick" => Some(f),
            _ => None,
        })
        .expect("Pick is a function");
    let sig = p.fn_sig(&pick.ret).expect("the return type keeps its signature");
    assert_eq!(sig.params.len(), 1);
    assert_eq!(sig.params[0].base, "I64");
}

#[test]
fn a_double_star_declarator_is_a_declaration() {
    // `CMemberLst **tmpm1,*tmpm2;` inside a class body is a member declaration
    // whose type is a pointer to a pointer. With only one star accepted after the
    // type, the statement parsed as multiplication and `tmpm1` reached the backend
    // as an unknown name (LexLib.HC:106).
    let p = program(
        "class CMemberLst\n{\n  CMemberLst *next;\n};\nclass CHash\n{\n  CMemberLst **tmpm1,*tmpm2;\n};\n",
    );
    let members = p
        .items
        .iter()
        .find_map(|i| match i {
            Item::Class(c) if c.name == "CHash" => Some(&c.fields),
            _ => None,
        })
        .expect("CHash is a class");
    let names: Vec<&str> = members.iter().map(|m| m.name.as_str()).collect();
    assert!(names.contains(&"tmpm1"), "members were {:?}", names);
    assert!(names.contains(&"tmpm2"), "members were {:?}", names);
}

#[test]
fn a_run_of_stars_is_still_a_declaration() {
    // Three stars read the same way as one: the run is the pointer depth.
    let p = program("U8 ***deep;\n");
    let names: Vec<&str> = p
        .items
        .iter()
        .filter_map(|i| match i {
            Item::Decl(g) => Some(g.name.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(names, vec!["deep"]);
}

#[test]
fn a_function_flag_carries_an_interrupt_number() {
    // The kernel declares every routine the compiler calls through an interrupt
    // with the number in the declaration: `public _intern IC_BSF I64 Bsf(I64 x);`
    // in KernelB.HH, where `IC_BSF` is `0x7E` in CompilerA.HH. By the time the
    // parser sees it the preprocessor has run, so the shape is a flag word, a
    // number, and then the return type. Reading the number as the start of an
    // expression left the whole declaration unparsed, and `_intern` reached the
    // backend as a name it could not resolve.
    let items = items("public _intern 0x7E I64 Bsf(I64 bit_field_val);\n");
    assert_eq!(items.len(), 1, "items were {:?}", items);
    match &items[0] {
        Item::Function(f) => {
            assert_eq!(f.name, "Bsf");
            assert_eq!(f.ret.base, "I64");
            assert_eq!(f.params.len(), 1);
            assert_eq!(f.interrupt_number, Some(0x7E));
            assert!(f.body.is_none());
        }
        other => panic!("expected a function, got {:?}", other),
    }
}

#[test]
fn a_function_flag_number_and_a_pointer_return_type() {
    // `public _intern IC_GS CCPU *Gs(...)`: the number sits in front of a return
    // type this file has not declared, so the star after the type name is the
    // pointer and not a multiplication.
    let p = program("public _intern 0x17 CCPU *Gs();\n");
    let functions: Vec<&Item> = p
        .items
        .iter()
        .filter(|i| matches!(i, Item::Function(_)))
        .collect();
    assert_eq!(functions.len(), 1, "items were {:?}", p.items);
    match functions[0] {
        Item::Function(f) => {
            assert_eq!(f.name, "Gs");
            assert_eq!(f.ret.base, "CCPU");
            assert_eq!(f.ret.pointers, 1);
            assert_eq!(f.interrupt_number, Some(0x17));
        }
        other => panic!("expected a function, got {:?}", other),
    }
}

#[test]
fn a_function_without_an_interrupt_number_records_none() {
    // A plain `U0 Main(){}` and `interrupt U0 IntMy40()` carry no number, so the
    // field stays empty and the backend has nothing to emit for a call.
    let items = items("U0 Main(){}\n");
    match &items[0] {
        Item::Function(f) => assert_eq!(f.interrupt_number, None),
        other => panic!("expected a function, got {:?}", other),
    }
}

#[test]
fn a_function_flag_can_sit_between_modifiers() {
    // `public argpop extern I64 CallStkGrow(...)` in KernelC.HH puts the flag
    // between two keyword modifiers. Consuming the keywords in one pass and the
    // flags in another left `argpop` to be read as the return type, and it
    // reached the backend as a name.
    let items = items("public argpop extern I64 CallStkGrow(I64 stk_size);\n");
    assert_eq!(items.len(), 1, "items were {:?}", items);
    match &items[0] {
        Item::Function(f) => {
            assert_eq!(f.name, "CallStkGrow");
            assert_eq!(f.ret.base, "I64");
            assert_eq!(f.params.len(), 1);
        }
        other => panic!("expected a function, got {:?}", other),
    }
}

#[test]
fn a_dolldoc_line_of_its_own_is_markup_and_not_code() {
    // `Demo/Games/Stadium.HC` puts `$SP,"<1>",BI=1$` in front of `CDC *background;`.
    // Reading the command as an expression made the declaration part of a print
    // statement, so the global disappeared and every `background->flags` was an
    // unknown name.
    let items = items("$SP,\"<1>\",BI=1$\nCDC *background;\nU0 F()\n{\n}\n");
    assert_eq!(items.len(), 2, "items were {:?}", items);
    match &items[0] {
        Item::Decl(d) => {
            assert_eq!(d.name, "background");
            assert_eq!(d.ty.base, "CDC");
            assert_eq!(d.ty.pointers, 1);
        }
        other => panic!("expected a declaration, got {:?}", other),
    }
}

#[test]
fn a_dolldoc_line_inside_a_body_is_markup_too() {
    // The same shape one level in: a `$...$` command followed by a declaration whose
    // type is a class name. A keyword type stops the expression parser by itself, a
    // name does not, so `CDC *p;` became part of the print statement and `p` was an
    // unknown name below it. The corpus has no such line inside a body today.
    let items = items("class CDC\n{\n  I64 flags;\n};\nU0 F()\n{\n  $SP,\"<1>\",BI=1$\n  CDC *p;\n  p->flags=1;\n}\n");
    assert_eq!(items.len(), 2, "items were {:?}", items);
    let body = match &items[1] {
        Item::Function(f) => f.body.as_ref().expect("a body"),
        other => panic!("expected a function, got {:?}", other),
    };
    let mut declares_p = false;
    fn walk(stmt: &Stmt, declares_p: &mut bool) {
        match stmt {
            Stmt::Decl(d) if d.name == "p" => *declares_p = true,
            Stmt::Block(items) => {
                for s in items {
                    walk(s, declares_p);
                }
            }
            _ => {}
        }
    }
    walk(body, &mut declares_p);
    assert!(declares_p, "the declaration of p is missing: {:?}", body);
}

#[test]
fn sizeof_takes_a_union_or_class_keyword() {
    // `sizeof(union V)` names the type with the declaration keyword in front of it.
    // `sizeof(V)` worked, so the keyword form failed quietly: the paren was read as
    // an expression and the parser stopped on `union`.
    let p = program("union V\n{\n  I64 a;\n  F64 b;\n};\nI64 n=sizeof(union V);\n");
    let init = p
        .items
        .iter()
        .find_map(|i| match i {
            Item::Decl(d) if d.name == "n" => d.init.as_ref(),
            _ => None,
        })
        .expect("n");
    match init {
        Expr::SizeofType(ty) => assert_eq!(ty.base, "V"),
        other => panic!("expected a sizeof of a type, got {:?}", other),
    }
}

#[test]
fn a_typedef_of_a_function_pointer_carries_its_signature() {
    // `typedef F64 (*Fp)(F64);` puts the name inside a declarator. Reading only
    // `typedef <type> <name>;` dropped the typedef silently, so every use of `Fp`
    // below it was an unknown name.
    let src = "typedef F64 (*Fp)(F64);\n";
    let items = items(src);
    let mut found = None;
    for item in &items {
        if let Item::Typedef { name, ty, .. } = item {
            found = Some((name.clone(), ty.clone()));
        }
    }
    let (name, ty) = found.expect("the typedef survives as a typedef");
    assert_eq!(name, "Fp");
    assert_eq!(ty.base, "F64");
    assert_eq!(ty.pointers, 1, "a pointer to a function");
}

#[test]
fn a_typedef_of_a_pointer_to_a_row_is_a_pointer_not_a_function_pointer() {
    // `typedef I64 (*Row)[4];` has brackets after the parens, which belong to what
    // the pointer points at: there is no signature to record.
    let items = items("typedef I64 (*Row)[4];\n");
    let mut found = false;
    for item in &items {
        if let Item::Typedef { name, ty, .. } = item {
            assert_eq!(name, "Row");
            assert_eq!(ty.base, "I64");
            assert_eq!(ty.pointers, 1);
            assert_eq!(ty.more, vec![4]);
            found = true;
        }
    }
    assert!(found, "the typedef survives as a typedef");
}

#[test]
fn a_plain_typedef_is_still_a_typedef() {
    assert_eq!(errors("typedef I64 MyInt;\n"), 0);
    assert_eq!(errors("typedef U8 *Str;\n"), 0);
}
