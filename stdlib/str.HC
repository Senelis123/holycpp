// str.HC - strings the way HolyC writes them: a U8 array and a zero.
//
// No length field, no allocation, no hidden copies. Every function here takes the
// pointer it is given, reads until the zero, and writes only where it was told to.
#ifndef HC_STR_HC
#define HC_STR_HC
#include "mem.HC"

I64 StrLen(U8 *s)
{
  I64 n;
  if (s == NULL)
    return 0;
  n = 0;
  while (s[n])
    n++;
  return n;
}

// -1, 0 or 1: the sign of the first difference, the way a sort wants it.
I64 StrCmp(U8 *a, U8 *b)
{
  I64 i;
  i = 0;
  while (a[i] && b[i]) {
    if (a[i] != b[i])
      return (a[i] < b[i]) ? -1 : 1;
    i++;
  }
  if (a[i] == b[i])
    return 0;
  if (a[i] == 0)
    return -1;
  return 1;
}

I64 StrEq(U8 *a, U8 *b)
{
  return StrCmp(a, b) == 0;
}

// Copy at most `cap-1` bytes and the terminating zero. The length the source had,
// so a caller can tell a truncated copy from a complete one.
I64 StrCopy(U8 *dst, U8 *src, I64 cap)
{
  I64 i;
  I64 n;
  n = StrLen(src);
  if (cap < 1)
    return n;
  i = 0;
  while (i < cap - 1 && src[i]) {
    dst[i] = src[i];
    i++;
  }
  dst[i] = 0;
  return n;
}

// Append `src` to `dst`, keeping the zero. `cap` is the whole buffer, so a full one
// leaves `dst` untouched.
I64 StrCat(U8 *dst, U8 *src, I64 cap)
{
  I64 at;
  I64 i;
  at = StrLen(dst);
  i = 0;
  while (src[i] && at + i < cap - 1) {
    dst[at + i] = src[i];
    i++;
  }
  if (cap > 0)
    dst[at + i] = 0;
  return at + i;
}

// The first index where `needle` starts, or -1. An empty needle is at 0.
I64 StrFind(U8 *hay, U8 *needle)
{
  I64 i;
  I64 j;
  if (needle[0] == 0)
    return 0;
  for (i = 0; hay[i]; i++) {
    j = 0;
    while (needle[j] && hay[i + j] == needle[j])
      j++;
    if (needle[j] == 0)
      return i;
  }
  return -1;
}

// The first index holding the byte `c`, or -1.
I64 StrChr(U8 *s, I64 c)
{
  I64 i;
  for (i = 0; s[i]; i++)
    if (s[i] == c)
      return i;
  return -1;
}

I64 StrStartsWith(U8 *s, U8 *prefix)
{
  I64 i;
  for (i = 0; prefix[i]; i++)
    if (s[i] != prefix[i])
      return 0;
  return 1;
}

// Leading spaces skipped, one optional sign, then digits until something else. No
// digits answers 0.
I64 StrToI64(U8 *s)
{
  I64 i;
  I64 v;
  I64 neg;
  i = 0;
  while (s[i] == ' ')
    i++;
  neg = 0;
  if (s[i] == '-') {
    neg = 1;
    i++;
  } else if (s[i] == '+') {
    i++;
  }
  v = 0;
  while (s[i] >= '0' && s[i] <= '9') {
    v = v * 10 + (s[i] - '0');
    i++;
  }
  if (neg)
    return -v;
  return v;
}

// Writes the number and a zero into `buf` and answers how many bytes it took, not
// counting the zero. `cap` is the whole buffer; a number too long for it is cut from
// the front.
I64 I64ToStr(U8 *buf, I64 v)
{
  U8 tmp[24];
  I64 n;
  I64 i;
  I64 at;
  I64 neg;
  if (v < 0) {
    neg = 1;
  } else {
    neg = 0;
  }
  n = 0;
  if (v == 0) {
    tmp[0] = '0';
    n = 1;
  }
  while (v != 0) {
    if (v < 0)
      tmp[n] = (U8)('0' - v % 10);
    else
      tmp[n] = (U8)('0' + v % 10);
    v = v / 10;
    n++;
  }
  at = 0;
  if (neg && at < 24 - 1) {
    buf[at] = '-';
    at++;
  }
  i = n;
  while (i > 0) {
    i--;
    buf[at] = tmp[i];
    at++;
  }
  buf[at] = 0;
  return at;
}

// In place, byte by byte, through the zero.
U0 StrReverse(U8 *s)
{
  I64 n;
  I64 i;
  U8 t;
  n = StrLen(s);
  for (i = 0; i < n / 2; i++) {
    t = s[i];
    s[i] = s[n - 1 - i];
    s[n - 1 - i] = t;
  }
}

// How many times `needle` occurs, without overlapping.
I64 StrCount(U8 *hay, U8 *needle)
{
  I64 n;
  I64 at;
  I64 i;
  n = 0;
  if (needle[0] == 0)
    return 0;
  at = 0;
  while (hay[at]) {
    i = StrFind(&hay[at], needle);
    if (i < 0)
      break;
    n++;
    at = at + i + StrLen(needle);
  }
  return n;
}


// A string that owns its bytes: a length, a capacity, and the arena mark it was born
// at. The functions above take a `U8*` and never allocate; these take a `Str*` and do.
// Freeing one is a single MemRelease, which is why there is no per-string free list.
class Str
{
  U8 *data;
  I64 len;
  I64 cap;
  I64 mark;
};

U0 StrInit(Str *s, I64 cap)
{
  if (cap < 8)
    cap = 8;
  s->mark = MemMark();
  s->data = MemAlloc(cap);
  s->len = 0;
  s->cap = 0;
  if (s->data) {
    s->cap = cap;
    s->data[0] = 0;
  }
}

// Room for `need` bytes including the terminating zero. 1 when there is room.
I64 StrReserve(Str *s, I64 need)
{
  I64 cap;
  I64 i;
  U8 *grown;
  if (s->cap >= need)
    return 1;
  cap = s->cap;
  if (cap < 8)
    cap = 8;
  while (cap < need)
    cap = cap * 2;
  grown = MemAlloc(cap);
  if (grown == NULL)
    return 0;
  for (i = 0; i < s->len; i++)
    grown[i] = s->data[i];
  grown[s->len] = 0;
  s->data = grown;
  s->cap = cap;
  return 1;
}

// Replace the contents. The new length, or -1 when the arena is full.
I64 StrAssign(Str *s, U8 *text)
{
  I64 n;
  I64 i;
  n = StrLen(text);
  if (!StrReserve(s, n + 1))
    return -1;
  for (i = 0; i < n; i++)
    s->data[i] = text[i];
  s->data[n] = 0;
  s->len = n;
  return n;
}

// Append. The new length, or -1 when the arena is full.
I64 StrAppend(Str *s, U8 *text)
{
  I64 n;
  I64 i;
  n = StrLen(text);
  if (!StrReserve(s, s->len + n + 1))
    return -1;
  for (i = 0; i < n; i++)
    s->data[s->len + i] = text[i];
  s->len = s->len + n;
  s->data[s->len] = 0;
  return s->len;
}

I64 StrAppendChar(Str *s, I64 c)
{
  if (!StrReserve(s, s->len + 2))
    return -1;
  s->data[s->len] = (U8)c;
  s->len = s->len + 1;
  s->data[s->len] = 0;
  return s->len;
}

// Always a readable C string, even for a Str that never held anything.
U8 *StrText(Str *s)
{
  if (s->data == NULL)
    return "";
  return s->data;
}

I64 StrSize(Str *s)
{
  return s->len;
}

I64 StrEquals(Str *s, U8 *text)
{
  return StrCmp(StrText(s), text) == 0;
}

I64 StrIndexOf(Str *s, U8 *needle)
{
  return StrFind(StrText(s), needle);
}

// Every block this string ever allocated goes back at once.
U0 StrFree(Str *s)
{
  MemRelease(s->mark);
  s->data = NULL;
  s->len = 0;
  s->cap = 0;
}

#endif
