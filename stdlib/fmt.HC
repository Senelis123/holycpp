// fmt.HC - integers written into a buffer the caller owns, in any base from 2 to 36.
//
// Nothing here allocates and nothing here prints: a caller that already has a buffer gets
// it filled, which is what a print statement, a log line or a hash key wants. Every
// function returns the number of bytes written, not counting the terminating zero, so
// `buf[n]` is where the string ends. `str.HC`'s `I64ToStr` writes base ten; this file
// writes any base and pads or aligns the answer.
#ifndef HC_FMT_HC
#define HC_FMT_HC
#include "str.HC"

// Lower case, so base 16 reads the way printf's %x does.
U8 *FmtDigits()
{
  return "0123456789abcdefghijklmnopqrstuvwxyz";
}

// The magnitude of a negative number, as an unsigned one. `-v` on the smallest I64
// overflows, so the bits become a U64 first and the negation happens there.
U64 FmtMagnitude(I64 v)
{
  U64 u;
  u = (U64)v;
  if (v < 0)
    u = 0 - u;
  return u;
}

// How many digits `u` needs in `base`. Zero needs one.
I64 FmtDigitsIn(U64 u, I64 base)
{
  I64 n;
  n = 1;
  while (u >= (U64)base) {
    u = u / (U64)base;
    n = n + 1;
  }
  return n;
}

// The digits of `u` in `base`, at least `n` of them, written at `buf` and turned round,
// with a zero at the end. The padding is zeros on the left of the number, which is the
// right of the reversed digits.
I64 FmtReverse(U8 *buf, U64 u, I64 base, I64 n)
{
  U8 *digits;
  I64 i;
  I64 j;
  U8 t;
  digits = FmtDigits();
  i = 0;
  while (u != 0) {
    buf[i] = digits[u % (U64)base];
    u = u / (U64)base;
    i = i + 1;
  }
  if (i == 0) {
    buf[0] = '0';
    i = 1;
  }
  while (i < n) {
    buf[i] = '0';
    i = i + 1;
  }
  j = 0;
  while (j < i / 2) {
    t = buf[j];
    buf[j] = buf[i - 1 - j];
    buf[i - 1 - j] = t;
    j = j + 1;
  }
  buf[i] = 0;
  return i;
}

// An unsigned number, no padding. `base` is 2 to 36.
I64 FmtU64(U8 *buf, U64 v, I64 base)
{
  return FmtReverse(buf, v, base, 1);
}

// A signed number, no padding: a minus in front and the magnitude after it.
I64 FmtI64(U8 *buf, I64 v, I64 base)
{
  I64 n;
  if (v >= 0)
    return FmtReverse(buf, (U64)v, base, 1);
  n = FmtReverse(buf + 1, FmtMagnitude(v), base, 1);
  buf[0] = '-';
  return n + 1;
}

// A signed number padded with zeros to `width` bytes counting the sign, the way printf's
// `%05d` pads -42 to "-0042" and not "00-42".
I64 FmtI64Pad(U8 *buf, I64 v, I64 base, I64 width)
{
  I64 digits;
  I64 sign;
  if (v < 0) {
    sign = 1;
  } else {
    sign = 0;
  }
  digits = FmtDigitsIn(FmtMagnitude(v), base);
  if (digits + sign < width)
    digits = width - sign;
  if (sign) {
    buf[0] = '-';
    return FmtReverse(buf + 1, FmtMagnitude(v), base, digits) + 1;
  }
  return FmtReverse(buf, (U64)v, base, digits);
}

// A signed number padded with spaces to `width` bytes, on the left or on the right. A
// number already that wide is left alone, the way printf's `%5d` leaves a longer one.
I64 FmtI64Align(U8 *buf, I64 v, I64 base, I64 width, I64 left)
{
  I64 n;
  I64 pad;
  I64 k;
  n = FmtI64(buf, v, base);
  if (n >= width)
    return n;
  pad = width - n;
  if (left) {
    k = 0;
    while (k < pad) {
      buf[n + k] = ' ';
      k = k + 1;
    }
    buf[width] = 0;
    return width;
  }
  // Right aligned: the digits move up by the padding, from the end backwards so nothing is
  // overwritten before it is read.
  k = n;
  while (k >= 0) {
    buf[k + pad] = buf[k];
    k = k - 1;
  }
  k = 0;
  while (k < pad) {
    buf[k] = ' ';
    k = k + 1;
  }
  return width;
}

#endif
