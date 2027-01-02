// The number forms the lexer has to read as one token each: a base prefix in either case, digit
// separators inside any of them, and a float with a separator. The expected values are the
// numbers themselves, and lex_fuzz.py checks that the compiler's lexer splits the same text the
// same way - it is what found `0o17` and `1_000_000` being split here.
#include "../std.HC"

I64 fails;
U8 buf[64];

U0 Check(U8 *text, I64 kind, I64 value)
{
  Lexer lx;
  Token t;
  LexInit(&lx, text);
  LexNext(&lx, &t);
  "%s -> %s %d\n", text, LexKindName(t.kind), t.value;
  if (t.kind != kind) {
    fails = fails + 1;
    "FAIL %s: kind %d, wanted %d\n", text, t.kind, kind;
  } else if (t.value != value) {
    fails = fails + 1;
    "FAIL %s: value %d, wanted %d\n", text, t.value, value;
  }
  // Nothing may be left over: the whole text has to be that one token.
  LexNext(&lx, &t);
  if (t.kind != TK_EOF) {
    fails = fails + 1;
    "FAIL %s: a second token was left\n", text;
  }
}

I64 Main()
{
  MemInit();
  Check("0", TK_NUMBER, 0);
  Check("42", TK_NUMBER, 42);
  Check("0x1F", TK_NUMBER, 31);
  Check("0X1f", TK_NUMBER, 31);
  Check("0b1011", TK_NUMBER, 11);
  Check("0o17", TK_NUMBER, 15);
  Check("0O17", TK_NUMBER, 15);
  Check("1_000_000", TK_NUMBER, 1000000);
  Check("0x_1F", TK_NUMBER, 31);
  Check("0o_17", TK_NUMBER, 15);
  Check("0b1_1", TK_NUMBER, 3);
  Check("1__0", TK_NUMBER, 10);
  Check("1.5", TK_FLOAT, 1);
  Check("1_0.5", TK_FLOAT, 10);
  Check("1e18", TK_FLOAT, 1);
  Check("2.5e-3", TK_FLOAT, 2);
  if (fails)
    return 1;
  return 42;
}
