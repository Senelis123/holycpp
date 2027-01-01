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
U8 *escapes;
U8 *ops;
U8 *floats;
U8 text[32];
U8 plain[32];

I64 Main()
{
  Lexer lx;
  Token t;
  I64 counts[8];
  I64 n;
  MemInit();
  program = "I64 Fib(I64 n)\n{\n  if (n < 2)\n    return n;\n  return Fib(n - 1) + Fib(n - 2);\n}\n\nU0 Main()\n{\n  I64 i;\n  i = 0;\n  while (i < 0x10) {\n    Print(Fib(i));\n    i = i + 1;\n  }\n}\n";
  floats = "x = 1.5; y = 2.0 + 0.25; z = 1e3; w = 12; v = 0b1010; u = 0x1f;\n";
  ops = "a->b == c && d != e;\nx += 1;\ny <<= 2;\nz = a <= b || c >= d;\n// tail\n/* block\n comment */\nw = 1;\n";
  escapes = "U8 c;\nc = 'A';\nc = '\\n';\nc = '\\\\';\nP(\"tab\\there\");\nP(\"q\\\"q\");\n";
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
  "char %d\n", counts[TK_CHAR];
  "float %d\n", counts[TK_FLOAT];
  Check(n == counts[TK_IDENT] + counts[TK_NUMBER] + counts[TK_STRING] + counts[TK_PUNCT] + counts[TK_KEYWORD], 1);
  Check(counts[TK_KEYWORD] == 8, 2);
  LexInit(&lx, escapes);
  while (LexNext(&lx, &t)) {
    LexLexeme(text, 32, escapes, &t);
    "tok %d %s %s\n", t.line, LexKindName(t.kind), text;
    if (t.kind == TK_CHAR)
      "chr %s %d\n", text, t.value;
    if (t.kind == TK_STRING) {
      LexUnescape(plain, 32, escapes, &t);
      "str %d %s\n", StrLen(plain), plain;
    }
  }
  LexInit(&lx, escapes);
  LexCount(&lx, counts);
  "esc_chars %d\n", counts[TK_CHAR];
  "esc_strings %d\n", counts[TK_STRING];
  LexInit(&lx, ops);
  while (LexNext(&lx, &t)) {
    LexLexeme(text, 32, ops, &t);
    "op %d %s %s\n", t.line, LexKindName(t.kind), text;
  }
  LexInit(&lx, floats);
  while (LexNext(&lx, &t)) {
    LexLexeme(text, 32, floats, &t);
    if (t.kind == TK_FLOAT)
      "flt %s %f\n", text, LexFloatValue(floats, &t);
    else
      "flt_tok %s %s\n", LexKindName(t.kind), text;
  }
  Check(counts[TK_CHAR] == 3, 3);
  Check(counts[TK_STRING] == 2, 4);
  if (fails)
    return 1;
  return 42;
}
