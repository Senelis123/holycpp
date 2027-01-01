// The stdlib's lexer over a piece of HolyC: count the tokens by kind, add the number
// values up, and answer with a checksum. The expected code was computed by an
// independent scan of the same text, so the lexer has to agree with it token for token.
#include "../stdlib/std.HC"

U8 *program;
U8 text[32];

I64 Main()
{
  Lexer lx;
  Token t;
  I64 counts[7];
  I64 n, numbers, sum;
  MemInit();
  program = "U0 Sort(I64 *a, I64 n)\n{\n  I64 i, j, t;\n  for (i = 1; i < n; i++) {\n    t = a[i];\n    j = i - 1;\n    while (j >= 0 && a[j] > t) {\n      a[j + 1] = a[j];\n      j = j - 1;\n    }\n    a[j + 1] = t;\n  }\n}\n";
  LexInit(&lx, program);
  sum = 0;
  numbers = 0;
  n = 0;
  while (LexNext(&lx, &t)) {
    if (t.kind == TK_NUMBER) {
      sum = sum + t.value;
      numbers++;
    }
    n++;
  }
  LexInit(&lx, program);
  LexCount(&lx, counts);
  "tokens %d idents %d numbers %d puncts %d keywords %d sum %d\n",
    n, counts[TK_IDENT], counts[TK_NUMBER], counts[TK_PUNCT], counts[TK_KEYWORD], sum;
  if (n != counts[TK_IDENT] + counts[TK_NUMBER] + counts[TK_PUNCT] + counts[TK_KEYWORD])
    return 1;
  if (numbers != counts[TK_NUMBER])
    return 2;
  return (counts[TK_IDENT] * 7 + counts[TK_NUMBER] * 11 + counts[TK_PUNCT] * 3 + counts[TK_KEYWORD] * 5 + sum) % 251;
}
