// lex.HC - turning source text into tokens.
//
// A compiler's front end starts here: walk a `U8*` once, and hand back a token at a
// time with its kind, its line, where it starts in the source, and the number it parsed
// if it is one. The scanner keeps no copy of the text, so a token is a slice and a
// lexeme is only materialised when a caller asks for it.
//
// This is not the compiler's own lexer - that one is in Rust and handles the whole
// TempleOS token set. This is the same shape in the language itself, which is what a
// HolyC++ program that reads HolyC++ will need when the compiler starts eating its own.
#ifndef HC_LEX_HC
#define HC_LEX_HC
#include "str.HC"

#define TK_EOF 0
#define TK_IDENT 1
#define TK_NUMBER 2
#define TK_STRING 3
#define TK_PUNCT 4
#define TK_KEYWORD 5

class Token
{
  I64 kind;
  I64 line;
  I64 start;
  I64 len;
  I64 value;
};

class Lexer
{
  U8 *src;
  I64 len;
  I64 at;
  I64 line;
};

U8 *LexKindName(I64 kind)
{
  if (kind == TK_IDENT)
    return "ident";
  if (kind == TK_NUMBER)
    return "number";
  if (kind == TK_STRING)
    return "string";
  if (kind == TK_PUNCT)
    return "punct";
  if (kind == TK_KEYWORD)
    return "keyword";
  return "eof";
}

// The words this language already has. A linear scan beats a table here: the list is
// ten entries long and building a map per lexer would allocate to answer a question
// with ten possible answers.
I64 LexIsKeyword(U8 *w)
{
  U8 *kw[10];
  I64 i;
  kw[0] = "if";
  kw[1] = "else";
  kw[2] = "while";
  kw[3] = "for";
  kw[4] = "return";
  kw[5] = "class";
  kw[6] = "U0";
  kw[7] = "I64";
  kw[8] = "U8";
  kw[9] = "break";
  for (i = 0; i < 10; i++)
    if (StrCmp(w, kw[i]) == 0)
      return 1;
  return 0;
}

I64 LexIsDigit(I64 c)
{
  if (c >= '0' && c <= '9')
    return 1;
  return 0;
}

I64 LexIsAlpha(I64 c)
{
  if (c >= 'a' && c <= 'z')
    return 1;
  if (c >= 'A' && c <= 'Z')
    return 1;
  if (c == '_')
    return 1;
  return 0;
}

I64 LexIsAlnum(I64 c)
{
  if (LexIsAlpha(c))
    return 1;
  if (LexIsDigit(c))
    return 1;
  return 0;
}

I64 LexIsSpace(I64 c)
{
  if (c == ' ')
    return 1;
  if (c == '\t')
    return 1;
  if (c == '\n')
    return 1;
  if (c == '\r')
    return 1;
  return 0;
}

U0 LexInit(Lexer *lx, U8 *src)
{
  lx->src = src;
  lx->len = StrLen(src);
  lx->at = 0;
  lx->line = 1;
}

// Whitespace and comments, with the line counter following the newlines.
U0 LexSkip(Lexer *lx)
{
  while (lx->at < lx->len) {
    if (LexIsSpace(lx->src[lx->at])) {
      if (lx->src[lx->at] == '\n')
        lx->line = lx->line + 1;
      lx->at = lx->at + 1;
      continue;
    }
    if (lx->src[lx->at] == '/' && lx->at + 1 < lx->len && lx->src[lx->at + 1] == '/') {
      while (lx->at < lx->len && lx->src[lx->at] != '\n')
        lx->at = lx->at + 1;
      continue;
    }
    break;
  }
}

// The next token, or 0 at the end of the source. The token is a slice: `start` and `len`
// index the lexer's own buffer.
I64 LexNext(Lexer *lx, Token *t)
{
  I64 c;
  I64 start;
  I64 value;
  I64 digits;
  I64 kind;
  LexSkip(lx);
  t->line = lx->line;
  t->start = lx->at;
  t->len = 0;
  t->value = 0;
  if (lx->at >= lx->len) {
    t->kind = TK_EOF;
    return 0;
  }
  c = lx->src[lx->at];
  if (LexIsAlpha(c)) {
    start = lx->at;
    while (lx->at < lx->len && LexIsAlnum(lx->src[lx->at]))
      lx->at = lx->at + 1;
    t->start = start;
    t->len = lx->at - start;
    kind = TK_IDENT;
    if (t->len < 32) {
      U8 word[32];
      I64 i;
      for (i = 0; i < t->len; i++)
        word[i] = lx->src[start + i];
      word[t->len] = 0;
      if (LexIsKeyword(word))
        kind = TK_KEYWORD;
    }
    t->kind = kind;
    return 1;
  }
  if (LexIsDigit(c)) {
    start = lx->at;
    value = 0;
    digits = 0;
    if (c == '0' && lx->at + 1 < lx->len && (lx->src[lx->at + 1] == 'x' || lx->src[lx->at + 1] == 'X')) {
      lx->at = lx->at + 2;
      while (lx->at < lx->len) {
        c = lx->src[lx->at];
        if (LexIsDigit(c)) {
          value = value * 16 + (c - '0');
        } else if (c >= 'a' && c <= 'f') {
          value = value * 16 + (c - 'a' + 10);
        } else if (c >= 'A' && c <= 'F') {
          value = value * 16 + (c - 'A' + 10);
        } else {
          break;
        }
        digits = digits + 1;
        lx->at = lx->at + 1;
      }
    } else {
      while (lx->at < lx->len && LexIsDigit(lx->src[lx->at])) {
        value = value * 10 + (lx->src[lx->at] - '0');
        digits = digits + 1;
        lx->at = lx->at + 1;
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
    lx->at = lx->at + 1;
    while (lx->at < lx->len && lx->src[lx->at] != '"') {
      if (lx->src[lx->at] == '\n')
        lx->line = lx->line + 1;
      lx->at = lx->at + 1;
    }
    if (lx->at < lx->len)
      lx->at = lx->at + 1;
    t->kind = TK_STRING;
    t->start = start;
    t->len = lx->at - start;
    return 1;
  }
  t->kind = TK_PUNCT;
  t->start = lx->at;
  t->len = 1;
  lx->at = lx->at + 1;
  return 1;
}

// The token's own text, copied into `out`. The quotes of a string token are kept.
U8 *LexLexeme(U8 *out, I64 cap, U8 *src, Token *t)
{
  I64 i;
  if (cap < 1)
    return out;
  for (i = 0; i < t->len && i < cap - 1; i++)
    out[i] = src[t->start + i];
  out[i] = 0;
  return out;
}

// Every token in the source, counted by kind. `counts` needs six slots.
U0 LexCount(Lexer *lx, I64 *counts)
{
  Token t;
  I64 i;
  for (i = 0; i < 6; i++)
    counts[i] = 0;
  while (LexNext(lx, &t))
    counts[t.kind] = counts[t.kind] + 1;
}

#endif
