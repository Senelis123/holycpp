// The lexer over a small HolyC function: every token printed with its line, kind and
// text, then the counts by kind. A C twin scans the same text its own way, so a token
// the two disagree about is a bug in one of them.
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
U8 text[32];

I64 Main()
{
  Lexer lx;
  Token t;
  I64 counts[6];
  I64 n;
  MemInit();
  program = "I64 Fib(I64 n)\n{\n  if (n < 2)\n    return n;\n  return Fib(n - 1) + Fib(n - 2);\n}\n\nU0 Main()\n{\n  I64 i;\n  i = 0;\n  while (i < 0x10) {\n    Print(Fib(i));\n    i = i + 1;\n  }\n}\n";
  LexInit(&lx, program);
  n = 0;
  while (LexNext(&lx, &t)) {
    LexLexeme(text, 32, program, &t);
    "tok %d %s %s\n", t.line, LexKindName(t.kind), text;
    if (t.kind == TK_NUMBER)
      "num %s %d\n", text, t.value;
    n++;
  }
  "tokens %d\n", n;
  LexInit(&lx, program);
  LexCount(&lx, counts);
  "ident %d\n", counts[TK_IDENT];
  "number %d\n", counts[TK_NUMBER];
  "string %d\n", counts[TK_STRING];
  "punct %d\n", counts[TK_PUNCT];
  "keyword %d\n", counts[TK_KEYWORD];
  Check(n == counts[TK_IDENT] + counts[TK_NUMBER] + counts[TK_STRING] + counts[TK_PUNCT] + counts[TK_KEYWORD], 1);
  Check(counts[TK_KEYWORD] == 8, 2);
  if (fails)
    return 1;
  return 42;
}
