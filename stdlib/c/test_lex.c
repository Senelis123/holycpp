/* The C twin of tests/test_lex.HC: a scanner written as one switch-driven loop instead
   of the HolyC++ lexer's functions, over the same text, printing the same lines. */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static int fails;
static void check(long ok, long id) { if (!ok) { fails++; printf("FAIL %ld\n", id); } }

enum { TK_EOF = 0, TK_IDENT = 1, TK_NUMBER = 2, TK_STRING = 3, TK_PUNCT = 4, TK_KEYWORD = 5 };

typedef struct { long kind, line, start, len, value; } Token;

typedef struct { const char *src; long len, at, line; } Lexer;

static const char *kind_name(long kind)
{
  switch (kind) {
    case TK_IDENT: return "ident";
    case TK_NUMBER: return "number";
    case TK_STRING: return "string";
    case TK_PUNCT: return "punct";
    case TK_KEYWORD: return "keyword";
    default: return "eof";
  }
}

static int is_digit(int c) { return c >= '0' && c <= '9'; }
static int is_alpha(int c) { return (c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z') || c == '_'; }
static int is_alnum(int c) { return is_alpha(c) || is_digit(c); }
static int is_space(int c) { return c == ' ' || c == '\t' || c == '\n' || c == '\r'; }

static int is_keyword(const char *w)
{
  static const char *kw[] = { "if", "else", "while", "for", "return", "class", "U0", "I64", "U8", "break" };
  size_t i;
  for (i = 0; i < sizeof kw / sizeof kw[0]; i++) if (strcmp(w, kw[i]) == 0) return 1;
  return 0;
}

static void lex_init(Lexer *lx, const char *src)
{
  lx->src = src;
  lx->len = (long)strlen(src);
  lx->at = 0;
  lx->line = 1;
}

static void lex_skip(Lexer *lx)
{
  while (lx->at < lx->len) {
    if (is_space(lx->src[lx->at])) {
      if (lx->src[lx->at] == '\n') lx->line++;
      lx->at++;
      continue;
    }
    if (lx->src[lx->at] == '/' && lx->at + 1 < lx->len && lx->src[lx->at + 1] == '/') {
      while (lx->at < lx->len && lx->src[lx->at] != '\n') lx->at++;
      continue;
    }
    break;
  }
}

static long lex_next(Lexer *lx, Token *t)
{
  int c;
  long start, value, digits, kind;
  char word[32];

  lex_skip(lx);
  t->line = lx->line;
  t->start = lx->at;
  t->len = 0;
  t->value = 0;
  if (lx->at >= lx->len) { t->kind = TK_EOF; return 0; }
  c = (unsigned char)lx->src[lx->at];
  if (is_alpha(c)) {
    start = lx->at;
    while (lx->at < lx->len && is_alnum((unsigned char)lx->src[lx->at])) lx->at++;
    t->start = start;
    t->len = lx->at - start;
    kind = TK_IDENT;
    if (t->len < 32) {
      memcpy(word, lx->src + start, (size_t)t->len);
      word[t->len] = 0;
      if (is_keyword(word)) kind = TK_KEYWORD;
    }
    t->kind = kind;
    return 1;
  }
  if (is_digit(c)) {
    start = lx->at;
    value = 0;
    digits = 0;
    if (c == '0' && lx->at + 1 < lx->len && (lx->src[lx->at + 1] == 'x' || lx->src[lx->at + 1] == 'X')) {
      lx->at += 2;
      while (lx->at < lx->len) {
        c = (unsigned char)lx->src[lx->at];
        if (is_digit(c)) value = value * 16 + (c - '0');
        else if (c >= 'a' && c <= 'f') value = value * 16 + (c - 'a' + 10);
        else if (c >= 'A' && c <= 'F') value = value * 16 + (c - 'A' + 10);
        else break;
        digits++;
        lx->at++;
      }
    } else {
      while (lx->at < lx->len && is_digit((unsigned char)lx->src[lx->at])) {
        value = value * 10 + (lx->src[lx->at] - '0');
        digits++;
        lx->at++;
      }
    }
    t->kind = TK_NUMBER;
    t->start = start;
    t->len = lx->at - start;
    t->value = value;
    return 1;
  }
  if (c == '"') {
    start = lx->at;
    lx->at++;
    while (lx->at < lx->len && lx->src[lx->at] != '"') {
      if (lx->src[lx->at] == '\n') lx->line++;
      lx->at++;
    }
    if (lx->at < lx->len) lx->at++;
    t->kind = TK_STRING;
    t->start = start;
    t->len = lx->at - start;
    return 1;
  }
  t->kind = TK_PUNCT;
  t->start = lx->at;
  t->len = 1;
  lx->at++;
  return 1;
}

static const char *lexeme(char *out, long cap, const char *src, const Token *t)
{
  long i;
  if (cap < 1) return out;
  for (i = 0; i < t->len && i < cap - 1; i++) out[i] = src[t->start + i];
  out[i] = 0;
  return out;
}

int main(void)
{
  const char *program =
    "I64 Fib(I64 n)\n{\n  if (n < 2)\n    return n;\n  return Fib(n - 1) + Fib(n - 2);\n}\n\n"
    "U0 Main()\n{\n  I64 i;\n  i = 0;\n  while (i < 0x10) {\n    Print(Fib(i));\n    i = i + 1;\n  }\n}\n";
  Lexer lx;
  Token t;
  char text[32];
  long n = 0, ident = 0, number = 0, string = 0, punct = 0, keyword = 0;

  lex_init(&lx, program);
  while (lex_next(&lx, &t)) {
    lexeme(text, 32, program, &t);
    printf("tok %ld %s %s\n", t.line, kind_name(t.kind), text);
    if (t.kind == TK_NUMBER) printf("num %s %ld\n", text, t.value);
    switch (t.kind) {
      case TK_IDENT: ident++; break;
      case TK_NUMBER: number++; break;
      case TK_STRING: string++; break;
      case TK_PUNCT: punct++; break;
      case TK_KEYWORD: keyword++; break;
      default: break;
    }
    n++;
  }
  printf("tokens %ld\n", n);
  printf("ident %ld\n", ident);
  printf("number %ld\n", number);
  printf("string %ld\n", string);
  printf("punct %ld\n", punct);
  printf("keyword %ld\n", keyword);
  check(n == ident + number + string + punct + keyword, 1);
  check(keyword == 8, 2);
  return fails ? 1 : 42;
}
