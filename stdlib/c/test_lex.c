/* The C twin of tests/test_lex.HC: a scanner written as one switch-driven loop instead
   of the HolyC++ lexer's functions, over the same text, printing the same lines. */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static int fails;
static void check(long ok, long id) { if (!ok) { fails++; printf("FAIL %ld\n", id); } }

enum { TK_EOF = 0, TK_IDENT = 1, TK_NUMBER = 2, TK_STRING = 3, TK_PUNCT = 4, TK_KEYWORD = 5, TK_CHAR = 6, TK_FLOAT = 7 };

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
    case TK_CHAR: return "char";
    case TK_FLOAT: return "float";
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
    if (lx->src[lx->at] == '/' && lx->at + 1 < lx->len && lx->src[lx->at + 1] == '*') {
      lx->at += 2;
      while (lx->at + 1 < lx->len && !(lx->src[lx->at] == '*' && lx->src[lx->at + 1] == '/')) {
        if (lx->src[lx->at] == '\n') lx->line++;
        lx->at++;
      }
      if (lx->at + 1 < lx->len) lx->at += 2;
      continue;
    }
    break;
  }
}

static long operator_len(Lexer *lx)
{
  int a = (unsigned char)lx->src[lx->at];
  int b, c;
  if (lx->at + 1 >= lx->len) return 1;
  b = (unsigned char)lx->src[lx->at + 1];
  if (lx->at + 2 < lx->len) {
    c = (unsigned char)lx->src[lx->at + 2];
    if ((a == '<' && b == '<' && c == '=') || (a == '>' && b == '>' && c == '=')) return 3;
  }
  if (a == '-' && b == '>') return 2;
  if (a == '+' && (b == '+' || b == '=')) return 2;
  if (a == '-' && (b == '-' || b == '=')) return 2;
  if (a == '=' && b == '=') return 2;
  if (a == '!' && b == '=') return 2;
  if (a == '<' && (b == '=' || b == '<')) return 2;
  if (a == '>' && (b == '=' || b == '>')) return 2;
  if (a == '&' && (b == '&' || b == '=')) return 2;
  if (a == '|' && (b == '|' || b == '=')) return 2;
  if (a == '*' && b == '=') return 2;
  if (a == '/' && b == '=') return 2;
  if (a == '%' && b == '=') return 2;
  if (a == '^' && b == '=') return 2;
  return 1;
}

static int escape_value(int c)
{
  switch (c) {
    case 'n': return 10;
    case 't': return 9;
    case 'r': return 13;
    case '0': return 0;
    case '\\': return 92;
    case '\'': return 39;
    case '"': return 34;
    default: return c;
  }
}

static long lex_next(Lexer *lx, Token *t)
{
  int c;
  long start, value, digits, kind, is_float, j;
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
    is_float = 0;
    if (c == '0' && lx->at + 1 < lx->len && (lx->src[lx->at + 1] == 'b' || lx->src[lx->at + 1] == 'B')) {
      lx->at += 2;
      while (lx->at < lx->len && (lx->src[lx->at] == '0' || lx->src[lx->at] == '1')) {
        value = value * 2 + (lx->src[lx->at] - '0');
        digits++;
        lx->at++;
      }
    } else if (c == '0' && lx->at + 1 < lx->len && (lx->src[lx->at + 1] == 'x' || lx->src[lx->at + 1] == 'X')) {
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
      if (lx->at + 1 < lx->len && lx->src[lx->at] == '.' && is_digit((unsigned char)lx->src[lx->at + 1])) {
        is_float = 1;
        lx->at++;
        while (lx->at < lx->len && is_digit((unsigned char)lx->src[lx->at])) lx->at++;
      }
      if (lx->at < lx->len && (lx->src[lx->at] == 'e' || lx->src[lx->at] == 'E')) {
        j = lx->at + 1;
        if (j < lx->len && (lx->src[j] == '+' || lx->src[j] == '-')) j++;
        if (j < lx->len && is_digit((unsigned char)lx->src[j])) {
          is_float = 1;
          lx->at = j;
          while (lx->at < lx->len && is_digit((unsigned char)lx->src[lx->at])) lx->at++;
        }
      }
    }
    t->kind = TK_NUMBER;
    if (is_float) t->kind = TK_FLOAT;
    t->start = start;
    t->len = lx->at - start;
    t->value = value;
    return 1;
  }
  if (c == '"') {
    start = lx->at;
    lx->at++;
    while (lx->at < lx->len && lx->src[lx->at] != '"') {
      if (lx->src[lx->at] == '\\' && lx->at + 1 < lx->len) { lx->at += 2; continue; }
      if (lx->src[lx->at] == '\n') lx->line++;
      lx->at++;
    }
    if (lx->at < lx->len) lx->at++;
    t->kind = TK_STRING;
    t->start = start;
    t->len = lx->at - start;
    return 1;
  }
  if (c == '\'') {
    start = lx->at;
    lx->at++;
    value = 0;
    while (lx->at < lx->len && lx->src[lx->at] != '\'' && lx->src[lx->at] != '\n') {
      if (lx->src[lx->at] == '\\' && lx->at + 1 < lx->len) {
        value = (value << 8) | escape_value((unsigned char)lx->src[lx->at + 1]);
        lx->at += 2;
      } else {
        value = (value << 8) | (unsigned char)lx->src[lx->at];
        lx->at++;
      }
    }
    if (lx->at < lx->len && lx->src[lx->at] == '\'') lx->at++;
    t->kind = TK_CHAR;
    t->start = start;
    t->len = lx->at - start;
    t->value = value;
    return 1;
  }
  t->kind = TK_PUNCT;
  t->start = lx->at;
  t->len = operator_len(lx);
  lx->at += t->len;
  return 1;
}

static long lex_unescape(char *out, long cap, const char *src, const Token *t)
{
  long i, n = 0, from = t->start, to = t->start + t->len;
  if (cap < 1) return 0;
  if (t->kind == TK_STRING && t->len >= 2) { from++; to--; }
  i = from;
  while (i < to && n < cap - 1) {
    if (src[i] == '\\' && i + 1 < to) { out[n] = (char)escape_value((unsigned char)src[i + 1]); i += 2; }
    else { out[n] = src[i]; i++; }
    n++;
  }
  out[n] = 0;
  return n;
}

static double lex_float_value(const char *src, const Token *t)
{
  long i = t->start, end = t->start + t->len, e, neg;
  double v = 0.0, scale = 0.1;
  while (i < end && is_digit((unsigned char)src[i])) { v = v * 10.0 + (src[i] - '0'); i++; }
  if (i < end && src[i] == '.') {
    i++;
    while (i < end && is_digit((unsigned char)src[i])) { v += (src[i] - '0') * scale; scale /= 10.0; i++; }
  }
  if (i < end && (src[i] == 'e' || src[i] == 'E')) {
    i++;
    neg = 0;
    if (i < end && (src[i] == '+' || src[i] == '-')) { if (src[i] == '-') neg = 1; i++; }
    e = 0;
    while (i < end && is_digit((unsigned char)src[i])) { e = e * 10 + (src[i] - '0'); i++; }
    for (i = 0; i < e; i++) v = neg ? v / 10.0 : v * 10.0;
  }
  return v;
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
  const char *floats = "x = 1.5; y = 2.0 + 0.25; z = 1e3; w = 12; v = 0b1010; u = 0x1f;\n";
  const char *ops = "a->b == c && d != e;\nx += 1;\ny <<= 2;\nz = a <= b || c >= d;\n// tail\n/* block\n comment */\nw = 1;\n";
  const char *escapes =
    "U8 c;\nc = 'A';\nc = '\\n';\nc = '\\\\';\nP(\"tab\\there\");\nP(\"q\\\"q\");\n";
  const char *program =
    "I64 Fib(I64 n)\n{\n  if (n < 2)\n    return n;\n  return Fib(n - 1) + Fib(n - 2);\n}\n\n"
    "U0 Main()\n{\n  I64 i;\n  i = 0;\n  while (i < 0x10) {\n    Print(Fib(i));\n    i = i + 1;\n  }\n}\n";
  Lexer lx;
  Token t;
  char text[32];
  char plain[32];
  long esc_chars = 0, esc_strings = 0;
  long n = 0, ident = 0, number = 0, string = 0, punct = 0, keyword = 0, chars = 0, floats_count = 0;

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
      case TK_CHAR: chars++; break;
      case TK_FLOAT: floats_count++; break;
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
  printf("char %ld\n", chars);
  printf("float %ld\n", floats_count);
  check(n == ident + number + string + punct + keyword + chars, 1);
  check(keyword == 8, 2);
  lex_init(&lx, escapes);
  while (lex_next(&lx, &t)) {
    lexeme(text, 32, escapes, &t);
    printf("tok %ld %s %s\n", t.line, kind_name(t.kind), text);
    if (t.kind == TK_CHAR) {
      printf("chr %s %ld\n", text, t.value);
      esc_chars++;
    }
    if (t.kind == TK_STRING) {
      long len = lex_unescape(plain, 32, escapes, &t);
      printf("str %ld %s\n", len, plain);
      esc_strings++;
    }
  }
  printf("esc_chars %ld\n", esc_chars);
  printf("esc_strings %ld\n", esc_strings);
  lex_init(&lx, ops);
  while (lex_next(&lx, &t)) {
    lexeme(text, 32, ops, &t);
    printf("op %ld %s %s\n", t.line, kind_name(t.kind), text);
  }
  lex_init(&lx, floats);
  while (lex_next(&lx, &t)) {
    lexeme(text, 32, floats, &t);
    if (t.kind == TK_FLOAT) printf("flt %s %f\n", text, lex_float_value(floats, &t));
    else printf("flt_tok %s %s\n", kind_name(t.kind), text);
  }
  check(esc_chars == 3, 3);
  check(esc_strings == 2, 4);
  return fails ? 1 : 42;
}
