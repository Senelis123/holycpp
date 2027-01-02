// A calculator over the stdlib's own lexer: expressions separated by semicolons, the four
// operators, parentheses and unary minus, evaluated with the precedence everyone expects. Each
// answer is printed right-aligned in eight bytes through fmt.HC, and the program answers with
// the sum of every byte it printed, modulo 251 - so the layout has to be right too, not just
// the arithmetic.
//
// The expected code was computed in Python: the same expressions evaluated with integers, the
// same "expr %d = %8d\n" lines, and their bytes summed.
#include "../stdlib/std.HC"

Lexer lx;
Token tok;
I64 failed;

U0 Advance()
{
  LexNext(&lx, &tok);
}

I64 EvalExpr();

I64 EvalAtom()
{
  I64 v;
  if (failed)
    return 0;
  if (tok.kind == TK_NUMBER) {
    v = tok.value;
    Advance();
    return v;
  }
  if (tok.kind == TK_PUNCT && tok.len == 1 && lx.src[tok.start] == '(') {
    Advance();
    v = EvalExpr();
    if (tok.kind == TK_PUNCT && tok.len == 1 && lx.src[tok.start] == ')')
      Advance();
    else
      failed = 1;
    return v;
  }
  if (tok.kind == TK_PUNCT && tok.len == 1 && lx.src[tok.start] == '-') {
    Advance();
    return 0 - EvalAtom();
  }
  failed = 1;
  return 0;
}

I64 EvalTerm()
{
  I64 v;
  I64 r;
  v = EvalAtom();
  while (!failed && tok.kind == TK_PUNCT && tok.len == 1 && (lx.src[tok.start] == '*' || lx.src[tok.start] == '/')) {
    if (lx.src[tok.start] == '*') {
      Advance();
      v = v * EvalAtom();
    } else {
      Advance();
      r = EvalAtom();
      if (r == 0)
        failed = 1;
      else
        v = v / r;
    }
  }
  return v;
}

I64 EvalExpr()
{
  I64 v;
  v = EvalTerm();
  while (!failed && tok.kind == TK_PUNCT && tok.len == 1 && (lx.src[tok.start] == '+' || lx.src[tok.start] == '-')) {
    if (lx.src[tok.start] == '+') {
      Advance();
      v = v + EvalTerm();
    } else {
      Advance();
      v = v - EvalTerm();
    }
  }
  return v;
}

I64 Main()
{
  U8 *program;
  U8 out[128];
  U8 label[32];
  U8 number[32];
  U8 *p;
  I64 n;
  I64 i;
  I64 at;
  I64 v;
  I64 sum;
  MemInit();
  program = "1+2*3; (1+2)*3; 100/7; 2*(3+4)*(5-1); -5+3; 12345*6789;";
  LexInit(&lx, program);
  sum = 0;
  n = 0;
  Advance();
  while (tok.kind != TK_EOF) {
    failed = 0;
    v = EvalExpr();
    if (failed) {
      "FAIL: expression %d did not parse\n", n;
      return 1;
    }
    // "expr <n> = <value right aligned in eight>\n", built whole so the bytes summed are the
    // bytes printed.
    FmtI64Align(number, v, 10, 8, 0);
    FmtI64(label, n, 10);
    at = 0;
    p = "expr ";
    i = 0;
    while (p[i] != 0) {
      out[at] = p[i];
      at = at + 1;
      i = i + 1;
    }
    i = 0;
    while (label[i] != 0) {
      out[at] = label[i];
      at = at + 1;
      i = i + 1;
    }
    p = " = ";
    i = 0;
    while (p[i] != 0) {
      out[at] = p[i];
      at = at + 1;
      i = i + 1;
    }
    i = 0;
    while (number[i] != 0) {
      out[at] = number[i];
      at = at + 1;
      i = i + 1;
    }
    out[at] = '\n';
    at = at + 1;
    out[at] = 0;
    "%s", out;
    i = 0;
    while (i < at) {
      sum = sum + out[i];
      i = i + 1;
    }
    n = n + 1;
    if (tok.kind == TK_PUNCT && tok.len == 1 && lx.src[tok.start] == ';')
      Advance();
    else if (tok.kind != TK_EOF) {
      "FAIL: expected ; after expression %d\n", n - 1;
      return 2;
    }
  }
  "expressions %d bytes %d\n", n, sum;
  return sum % 251;
}
