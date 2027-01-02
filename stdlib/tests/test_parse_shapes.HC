// The declaration and statement shapes the corpus files needed, each parsed on its own and
// counted: a macro in front of a type, an `import` directive, a type passed where an
// argument would go, try/catch, and a dimension that names a constant. The expected counts
// are what `holycpp parse` prints for the same text, except the first, where the note says
// why this parser counts differently on purpose.
#include "../std.HC"

I64 fails;

U0 Check(I64 ok, I64 id)
{
  if (!ok) {
    fails = fails + 1;
    "FAIL %d\n", id;
  }
}

U0 CheckParse(U8 *text, I64 want_funcs, I64 want_stmts, I64 id)
{
  Parser p;
  I64 funcs, stmts;
  ParseInit(&p, text);
  ParseProgram(&p);
  ParseCount(&p, &funcs, &stmts);
  "funcs %d stmts %d errors %d\n", funcs, stmts, p.errors;
  Check(p.errors == 0, id * 10);
  Check(funcs == want_funcs, id * 10 + 1);
  Check(stmts == want_stmts, id * 10 + 2);
  ParseFree(&p);
}

I64 Main()
{
  MemInit();
  // A macro in front of a type is part of the type, so this is one declaration and no
  // statement. The compiler's parser reads `_extern` as an attribute, finds the macro where
  // it wants the type, and recovers with the line as a statement, so it prints 1 statement
  // for the same text; the counts differ by that line on purpose.
  CheckParse("_extern CMP_TEMPLATES U32 cmp_templates[1];\n", 0, 0, 1);
  // `import` says where a function comes from: not a function here, and not one there.
  CheckParse("import U8 *Doc2PlainText(CDoc *doc,CDocEntry *doc_e);\n", 0, 0, 2);
  // A type where an argument would go, with `++` after the call and `*` in front of it.
  CheckParse("U0 F()\n{\n  cnt=*ptr(I64 *)++;\n}\n", 1, 2, 3);
  // The handler after `catch` is read and not counted, the way the compiler counts it.
  CheckParse("U0 F()\n{\n  try {\n    a=1;\n  } catch\n    b=2;\n}\n", 1, 3, 4);
  // `I64 a[B*20];` is one declarator: the name in the dimension is not a second one.
  CheckParse("U0 F()\n{\n  I64 a[B*20];\n  a[0]=1;\n}\n", 1, 3, 5);
  // The false branch of a conditional is a conditional expression, so the `&` binds inside it.
  CheckParse("U0 F()\n{\n  j = (1) ? (2) : (3) & (4) ? (5) : (6);\n}\n", 1, 2, 6);
  // A comma expression inside parentheses: the value is the last operand and the parse carries
  // on to the close.
  CheckParse("U0 F()\n{\n  c = ((1.5) ? (2 * d[4]) : (3), 4.5);\n}\n", 1, 2, 7);
  if (fails)
    return 1;
  return 42;
}
