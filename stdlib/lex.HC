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
#define TK_CHAR 6
#define TK_FLOAT 7

// The quote characters as numbers. A char literal for an escaped single quote is a
// shape this compiler still reads as zero, so the scanner compares bytes instead.
#define LEX_SQUOTE 39
#define LEX_DQUOTE 34
#define LEX_BACKSLASH 92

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
  if (kind == TK_CHAR)
    return "char";
  if (kind == TK_FLOAT)
    return "float";
  return "eof";
}

// The words this language already has, the same set the compiler's own lexer calls a
// keyword. A linear scan beats a table here: the list is the compiler's forty-nine and building a map
// per lexer would allocate to answer a question with forty possible answers.
I64 LexIsKeyword(U8 *w)
{
  U8 *kw[49];
  I64 i;
  kw[0] = "I0";
  kw[1] = "I8";
  kw[2] = "I16";
  kw[3] = "I32";
  kw[4] = "I64";
  kw[5] = "U0";
  kw[6] = "U8";
  kw[7] = "U16";
  kw[8] = "U32";
  kw[9] = "U64";
  kw[10] = "F64";
  kw[11] = "F32";
  kw[12] = "Bool";
  kw[13] = "class";
  kw[14] = "union";
  kw[15] = "enum";
  kw[16] = "public";
  kw[17] = "extern";
  kw[18] = "asm";
  kw[19] = "if";
  kw[20] = "else";
  kw[21] = "for";
  kw[22] = "while";
  kw[23] = "do";
  kw[24] = "switch";
  kw[25] = "case";
  kw[26] = "default";
  kw[27] = "break";
  kw[28] = "continue";
  kw[29] = "return";
  kw[30] = "goto";
  kw[31] = "try";
  kw[32] = "catch";
  kw[33] = "sizeof";
  kw[34] = "mut";
  kw[35] = "in";
  kw[36] = "typedef";
  kw[37] = "static";
  kw[38] = "TRUE";
  kw[39] = "true";
  kw[40] = "FALSE";
  kw[41] = "false";
  kw[42] = "NULL";
  kw[43] = "null";
  kw[44] = "import";
  kw[45] = "unsafe";
  kw[46] = "where";
  kw[47] = "requires";
  kw[48] = "ensures";
  for (i = 0; i < 49; i++)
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
    // A backslash at the end of a line joins it to the next one, which is how the corpus
    // writes a long string initialiser over several lines.
    if (lx->src[lx->at] == LEX_BACKSLASH && lx->at + 1 < lx->len && (lx->src[lx->at + 1] == '\n' || lx->src[lx->at + 1] == '\r')) {
      lx->line = lx->line + 1;
      lx->at = lx->at + 2;
      continue;
    }
    if (lx->src[lx->at] == '/' && lx->at + 1 < lx->len && lx->src[lx->at + 1] == '/') {
      while (lx->at < lx->len && lx->src[lx->at] != '\n')
        lx->at = lx->at + 1;
      continue;
    }
    if (lx->src[lx->at] == '/' && lx->at + 1 < lx->len && lx->src[lx->at + 1] == '*') {
      lx->at = lx->at + 2;
      while (lx->at + 1 < lx->len && !(lx->src[lx->at] == '*' && lx->src[lx->at + 1] == '/')) {
        if (lx->src[lx->at] == '\n')
          lx->line = lx->line + 1;
        lx->at = lx->at + 1;
      }
      if (lx->at + 1 < lx->len)
        lx->at = lx->at + 2;
      continue;
    }
    break;
  }
}

// The byte an escape stands for. An unknown escape stands for itself, which is what C
// does with `\q` and what keeps a stray backslash from eating the next character.
I64 LexEscapeValue(I64 c)
{
  if (c == 'n')
    return 10;
  if (c == 't')
    return 9;
  if (c == 'r')
    return 13;
  if (c == '0')
    return 0;
  if (c == LEX_BACKSLASH)
    return 92;
  if (c == LEX_SQUOTE)
    return 39;
  if (c == LEX_DQUOTE)
    return 34;
  return c;
}

// How many characters the operator at the cursor takes: three for `<<=` and `>>=`, two
// for the rest of C's multi-character operators, one otherwise. The corpus needs `->`
// and `&&` more than anything else, and a scanner that reads them as two tokens produces
// a different token stream from the one the compiler's own lexer produces.
I64 LexOperatorLen(Lexer *lx)
{
  U8 a;
  U8 b;
  U8 c;
  a = lx->src[lx->at];
  if (lx->at + 1 >= lx->len)
    return 1;
  b = lx->src[lx->at + 1];
  if (lx->at + 2 < lx->len) {
    c = lx->src[lx->at + 2];
    if ((a == '<' && b == '<' && c == '=') || (a == '>' && b == '>' && c == '='))
      return 3;
  }
  if (a == '.' && b == '.')
    return 2;
  if (a == '-' && b == '>')
    return 2;
  if (a == '+' && (b == '+' || b == '='))
    return 2;
  if (a == '-' && (b == '-' || b == '='))
    return 2;
  if (a == '=' && b == '=')
    return 2;
  if (a == '!' && b == '=')
    return 2;
  if (a == '<' && (b == '=' || b == '<'))
    return 2;
  if (a == '>' && (b == '=' || b == '>'))
    return 2;
  if (a == '&' && (b == '&' || b == '='))
    return 2;
  if (a == '|' && (b == '|' || b == '='))
    return 2;
  if (a == '*' && b == '=')
    return 2;
  if (a == '/' && b == '=')
    return 2;
  if (a == '%' && b == '=')
    return 2;
  if (a == '^' && b == '=')
    return 2;
  return 1;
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
  I64 is_float;
  I64 j;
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
    is_float = 0;
    if (c == '0' && lx->at + 1 < lx->len && (lx->src[lx->at + 1] == 'b' || lx->src[lx->at + 1] == 'B')) {
      lx->at = lx->at + 2;
      while (lx->at < lx->len && (lx->src[lx->at] == '_' || lx->src[lx->at] == '0' || lx->src[lx->at] == '1')) {
        if (lx->src[lx->at] == '_') {
          lx->at = lx->at + 1;
          continue;
        }
        value = value * 2 + (lx->src[lx->at] - '0');
        digits = digits + 1;
        lx->at = lx->at + 1;
      }
    } else if (c == '0' && lx->at + 1 < lx->len && (lx->src[lx->at + 1] == 'o' || lx->src[lx->at + 1] == 'O')) {
      // `0o17` is base eight, the spelling the compiler's own lexer takes.
      lx->at = lx->at + 2;
      while (lx->at < lx->len && (lx->src[lx->at] == '_' || (lx->src[lx->at] >= '0' && lx->src[lx->at] <= '7'))) {
        if (lx->src[lx->at] == '_') {
          lx->at = lx->at + 1;
          continue;
        }
        value = value * 8 + (lx->src[lx->at] - '0');
        digits = digits + 1;
        lx->at = lx->at + 1;
      }
    } else if (c == '0' && lx->at + 1 < lx->len && (lx->src[lx->at + 1] == 'x' || lx->src[lx->at + 1] == 'X')) {
      lx->at = lx->at + 2;
      while (lx->at < lx->len) {
        c = lx->src[lx->at];
        if (c == '_') {
          lx->at = lx->at + 1;
          continue;
        }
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
      while (lx->at < lx->len && (LexIsDigit(lx->src[lx->at]) || lx->src[lx->at] == '_')) {
        if (lx->src[lx->at] == '_') {
          lx->at = lx->at + 1;
          continue;
        }
        value = value * 10 + (lx->src[lx->at] - '0');
        digits = digits + 1;
        lx->at = lx->at + 1;
      }
      // A decimal point followed by a digit makes this a float. `1.5` is one token and
      // `a.b` is not, which is the rule the compiler's own lexer follows.
      if (lx->at + 1 < lx->len && lx->src[lx->at] == '.' && LexIsDigit(lx->src[lx->at + 1])) {
        is_float = 1;
        lx->at = lx->at + 1;
        while (lx->at < lx->len && (LexIsDigit(lx->src[lx->at]) || lx->src[lx->at] == '_'))
          lx->at = lx->at + 1;
      }
      // An exponent makes it a float even without a decimal point: `1e18` is one token.
      if (lx->at < lx->len && (lx->src[lx->at] == 'e' || lx->src[lx->at] == 'E')) {
        j = lx->at + 1;
        if (j < lx->len && (lx->src[j] == '+' || lx->src[j] == '-'))
          j = j + 1;
        if (j < lx->len && LexIsDigit(lx->src[j])) {
          is_float = 1;
          lx->at = j;
          while (lx->at < lx->len && (LexIsDigit(lx->src[lx->at]) || lx->src[lx->at] == '_'))
            lx->at = lx->at + 1;
        }
      }
    }
    t->kind = TK_NUMBER;
    if (is_float)
      t->kind = TK_FLOAT;
    t->start = start;
    t->len = lx->at - start;
    t->value = value;
    return 1;
  }
  if (c == LEX_DQUOTE) {
    start = lx->at;
    lx->at = lx->at + 1;
    while (lx->at < lx->len && lx->src[lx->at] != LEX_DQUOTE) {
      if (lx->src[lx->at] == LEX_BACKSLASH && lx->at + 1 < lx->len) {
        lx->at = lx->at + 2;
        continue;
      }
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
  if (c == LEX_SQUOTE) {
    start = lx->at;
    lx->at = lx->at + 1;
    value = 0;
    // TempleOS packs up to eight characters into one constant and writes them as
    // '$$' or 'ab', so a character literal runs until the closing quote, not one byte.
    while (lx->at < lx->len && lx->src[lx->at] != LEX_SQUOTE && lx->src[lx->at] != '\n') {
      if (lx->src[lx->at] == LEX_BACKSLASH && lx->at + 1 < lx->len) {
        value = (value << 8) | LexEscapeValue(lx->src[lx->at + 1]);
        lx->at = lx->at + 2;
      } else {
        value = (value << 8) | lx->src[lx->at];
        lx->at = lx->at + 1;
      }
    }
    if (lx->at < lx->len && lx->src[lx->at] == LEX_SQUOTE)
      lx->at = lx->at + 1;
    t->kind = TK_CHAR;
    t->start = start;
    t->len = lx->at - start;
    t->value = value;
    return 1;
  }
  t->kind = TK_PUNCT;
  t->start = lx->at;
  t->len = LexOperatorLen(lx);
  lx->at = lx->at + t->len;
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

// The token's text with the escapes decoded and, for a string, the quotes dropped. This
// is what a caller wants from a string token: the bytes the program meant, not the
// source's spelling of them.
I64 LexUnescape(U8 *out, I64 cap, U8 *src, Token *t)
{
  I64 i;
  I64 n;
  I64 from;
  I64 to;
  if (cap < 1)
    return 0;
  from = t->start;
  to = t->start + t->len;
  if (t->kind == TK_STRING && t->len >= 2) {
    from = from + 1;
    to = to - 1;
  }
  i = from;
  n = 0;
  while (i < to && n < cap - 1) {
    if (src[i] == LEX_BACKSLASH && i + 1 < to) {
      out[n] = (U8)LexEscapeValue(src[i + 1]);
      i = i + 2;
    } else {
      out[n] = src[i];
      i = i + 1;
    }
    n++;
  }
  out[n] = 0;
  return n;
}

// The value of a float token, parsed from its own text. The integer part is exact, the
// fraction is summed digit by digit, and there is no exponent form: a token like `1e3`
// is still two tokens here, and a caller that needs exponents parses the text itself.
F64 LexFloatValue(U8 *src, Token *t)
{
  I64 i;
  I64 end;
  F64 v;
  F64 scale;
  I64 neg;
  I64 e;
  v = 0.0;
  scale = 0.1;
  i = t->start;
  end = t->start + t->len;
  while (i < end && LexIsDigit(src[i])) {
    v = v * 10.0 + (F64)(src[i] - '0');
    i = i + 1;
  }
  if (i < end && src[i] == '.') {
    i = i + 1;
    while (i < end && LexIsDigit(src[i])) {
      v = v + (F64)(src[i] - '0') * scale;
      scale = scale / 10.0;
      i = i + 1;
    }
  }
  if (i < end && (src[i] == 'e' || src[i] == 'E')) {
    i = i + 1;
    neg = 0;
    if (i < end && (src[i] == '+' || src[i] == '-')) {
      if (src[i] == '-')
        neg = 1;
      i = i + 1;
    }
    e = 0;
    while (i < end && LexIsDigit(src[i])) {
      e = e * 10 + (src[i] - '0');
      i = i + 1;
    }
    for (i = 0; i < e; i++)
      if (neg)
        v = v / 10.0;
      else
        v = v * 10.0;
  }
  return v;
}

// Every token in the source, counted by kind. `counts` needs eight slots.
U0 LexCount(Lexer *lx, I64 *counts)
{
  Token t;
  I64 i;
  for (i = 0; i < 8; i++)
    counts[i] = 0;
  while (LexNext(lx, &t))
    counts[t.kind] = counts[t.kind] + 1;
}

#endif
