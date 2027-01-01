// The parser over a small program: the tree it builds, dumped one node per line, and the
// two counts the compiler's own parser reports for the same file (2 functions, 12
// statements). parse_check.py is the wider check, against the compiler, over whole files.
#include "../std.HC"

I64 fails;

U0 Check(I64 ok, I64 id)
{
  if (!ok) {
    fails = fails + 1;
    "FAIL %d\n", id;
  }
}

U8 *program;
U8 text[64];

I64 Main()
{
  Parser p;
  I64 funcs, stmts;
  MemInit();
  program = "I64 Fib(I64 n)\n{\n  if (n<2) return n;\n  return Fib(n-1)+Fib(n-2);\n}\n\nI64 Main()\n{\n  I64 i, total;\n  total=0;\n  for (i=0;i<10;i++)\n    total=total+Fib(i);\n  return total;\n}\n";
  ParseInit(&p, program);
  ParseProgram(&p);
  ParseCount(&p, &funcs, &stmts);
  "funcs %d stmts %d errors %d\n", funcs, stmts, p.errors;
  ParseDump(&p, 0, 0, text, 64);
  "nodes %d\n", RVecLen(&p.nodes);
  Check(p.errors == 0, 1);
  Check(funcs == 2, 2);
  Check(stmts == 12, 3);
  if (fails)
    return 1;
  return 42;
}
