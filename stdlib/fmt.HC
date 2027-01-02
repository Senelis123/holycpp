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


// The bits of a double, so the mantissa and the exponent can be read instead of guessed at.
class FmtBits
{
  union
  {
    F64 f;
    U64 u;
  };
};

// The mantissa and the binary exponent of `v`, and whether it was written with a minus. A
// subnormal has no implicit leading one, which is why the mantissa is returned rather than
// assumed to be 53 bits wide.
U0 FmtUnpack(F64 v, U64 *mant, I64 *e2, I64 *neg)
{
  FmtBits b;
  U64 u;
  I64 exp;
  b.f = v;
  u = b.u;
  *neg = 0;
  if ((u >> 63) != 0)
    *neg = 1;
  exp = (I64)((u >> 52) & 2047);
  *mant = u & 4503599627370495;
  if (exp == 0) {
    *e2 = 0 - 1074;
  } else {
    *mant = *mant | 4503599627370496;
    *e2 = exp - 1075;
  }
}

// The first `sig` significant digits of `mant * 2^e2`, rounded the way printf rounds the last
// one, with the decimal exponent of the leading digit in `*x`. Answers 0 when the value is
// zero, and `sig` otherwise.
//
// The digits are exact, not the double's idea of them: scaling by 10^s and dividing by 2^-e2
// is `mant * 10^s` over `2^-e2` with nothing lost, and the digits past the printed ones are
// truncated rather than rounded, so the last printed digit is decided once. Rounding there as
// well is what turned 9.995 into 10.00, where the truncated digits are 9994999... and printf
// answers 9.99.
//
// The scale is chosen, not guessed: the quotient has about `log10(mant) + s + 0.30103*e2`
// digits, so asking for `sig` + 20 of them and solving for s is one multiplication of log10(2),
// and it works for a subnormal too.
I64 FmtSigDigits(U64 mant, I64 e2, I64 sig, U8 *digits, I64 *x)
{
  Big m;
  Big rem;
  Big ten;
  U64 wide;
  I64 bits;
  I64 scale;
  I64 len;
  I64 i;
  I64 c;
  I64 up;
  if (mant == 0) {
    digits[0] = '0';
    *x = 0;
    return 0;
  }
  bits = 1;
  wide = mant;
  while (wide > 1) {
    wide = wide >> 1;
    bits = bits + 1;
  }
  scale = sig + 20;
  if (e2 < 0)
    scale = scale + (I64)(((F64)((0 - e2) - bits)) * 0.30102999566398114);
  if (scale < 0)
    scale = 0;
  len = 0;
  i = 0;
  while (i < 3) {
    BigSetU64(&m, mant);
    BigSetI64(&ten, 10);
    c = 0;
    while (c < scale) {
      BigMul(&m, &m, &ten);
      c = c + 1;
    }
    BigInit(&rem);
    if (e2 >= 0)
      BigShl(&m, e2);
    else
      BigShr(&m, 0 - e2, &rem);
    len = BigToStr(digits, &m);
    if (len > sig + 1)
      break;
    scale = scale + (sig + 2 - len) + 2;
    i = i + 1;
  }
  *x = (len - 1) - scale;
  // Round the digit string to `sig` digits, the way printf rounds the last one.
  up = 0;
  if (len > sig) {
    if (digits[sig] > '5') {
      up = 1;
    } else if (digits[sig] == '5') {
      i = sig + 1;
      while (i < len) {
        if (digits[i] != '0')
          up = 1;
        i = i + 1;
      }
      if (up == 0 && ((digits[sig - 1] - '0') % 2) != 0)
        up = 1;
    }
    if (up) {
      i = sig - 1;
      while (i >= 0) {
        if (digits[i] != '9') {
          digits[i] = digits[i] + 1;
          up = 0;
          break;
        }
        digits[i] = '0';
        i = i - 1;
      }
      if (up) {
        // 999... rounded up to 1000...: the leading digit becomes one and the exponent grows.
        digits[0] = '1';
        *x = *x + 1;
      }
    }
  }
  // A short digit string is padded on the right: 1e300 has one significant digit and printf
  // still writes the zeros it was asked for.
  while (len < sig) {
    digits[len] = '0';
    len = len + 1;
  }
  digits[sig] = 0;
  return sig;
}

// A F64 with `places` digits after the point, rounded the way printf rounds: to the nearest
// value, and to the even digit on an exact half (2.5 at no places is "2", 3.5 is "4").
//
// The digits are exact, not the double's idea of them: `mantissa * 10^places` divided by
// `2^-exponent` is the scaled value with nothing lost, and the remainder of that division is
// the tie-breaker. Rounding from the double's own arithmetic instead loses the difference
// exactly where it matters: 0.05 is a double just above the half, and a writer that multiplies
// by ten answers 0.0 where printf answers 0.1.
I64 FmtF64(U8 *buf, F64 v, I64 places)
{
  Big m;
  Big rem;
  Big half;
  Big ten;
  Big one;
  U8 digits[BIG_LIMBS * 10 + 4];
  U64 mant;
  I64 e2;
  I64 neg;
  I64 len;
  I64 at;
  I64 i;
  I64 c;
  if (places < 0)
    places = 0;
  if (places > 20)
    places = 20;
  FmtUnpack(v, &mant, &e2, &neg);
  BigSetU64(&m, mant);
  BigSetI64(&ten, 10);
  i = 0;
  while (i < places) {
    BigMul(&m, &m, &ten);
    i = i + 1;
  }
  BigInit(&rem);
  if (e2 >= 0) {
    BigShl(&m, e2);
  } else {
    BigShr(&m, 0 - e2, &rem);
    // The remainder decides the last digit: over half rounds up, exactly half rounds to the
    // even digit, under half leaves it.
    BigSetPow2(&half, (0 - e2) - 1);
    c = BigCmp(&rem, &half);
    if (c == 0) {
      if ((m.w[0] & 1) != 0)
        c = 1;
    }
    if (c > 0) {
      BigSetI64(&one, 1);
      BigAdd(&m, &m, &one);
    }
  }
  len = BigToStr(digits, &m);
  at = 0;
  if (neg) {
    buf[at] = '-';
    at = at + 1;
  }
  if (places == 0) {
    i = 0;
    while (i < len) {
      buf[at] = digits[i];
      at = at + 1;
      i = i + 1;
    }
  } else if (len <= places) {
    buf[at] = '0';
    at = at + 1;
    buf[at] = '.';
    at = at + 1;
    i = 0;
    while (i < places - len) {
      buf[at] = '0';
      at = at + 1;
      i = i + 1;
    }
    i = 0;
    while (i < len) {
      buf[at] = digits[i];
      at = at + 1;
      i = i + 1;
    }
  } else {
    i = 0;
    while (i < len - places) {
      buf[at] = digits[i];
      at = at + 1;
      i = i + 1;
    }
    buf[at] = '.';
    at = at + 1;
    while (i < len) {
      buf[at] = digits[i];
      at = at + 1;
      i = i + 1;
    }
  }
  buf[at] = 0;
  return at;
}

// A F64 in exponent form, the way printf's "%.*e" writes it: one digit, the point, `places`
// digits, then `e`, a sign and at least two exponent digits.
I64 FmtF64Exp(U8 *buf, F64 v, I64 places)
{
  U8 digits[BIG_LIMBS * 10 + 4];
  U64 mant;
  I64 e2;
  I64 neg;
  I64 x;
  I64 at;
  I64 i;
  if (places < 0)
    places = 0;
  if (places > 20)
    places = 20;
  FmtUnpack(v, &mant, &e2, &neg);
  at = 0;
  if (neg) {
    buf[at] = '-';
    at = at + 1;
  }
  if (mant == 0) {
    // Zero has no exponent of its own: printf answers 0.000e+00.
    buf[at] = '0';
    at = at + 1;
    if (places > 0) {
      buf[at] = '.';
      at = at + 1;
      i = 0;
      while (i < places) {
        buf[at] = '0';
        at = at + 1;
        i = i + 1;
      }
    }
    x = 0;
  } else {
    FmtSigDigits(mant, e2, places + 1, digits, &x);
    buf[at] = digits[0];
    at = at + 1;
    if (places > 0) {
      buf[at] = '.';
      at = at + 1;
      i = 1;
      while (i <= places) {
        buf[at] = digits[i];
        at = at + 1;
        i = i + 1;
      }
    }
  }
  buf[at] = 'e';
  at = at + 1;
  if (x < 0) {
    buf[at] = '-';
    at = at + 1;
    x = 0 - x;
  } else {
    buf[at] = '+';
    at = at + 1;
  }
  at = at + FmtI64Pad(buf + at, x, 10, 2);
  return at;
}

// A F64 the way printf's "%.*g" writes it: `precision` significant digits, trailing zeros
// dropped, and the exponent form when the decimal exponent is below -4 or at least the
// precision. `precision` is 1 to 17 here; printf reads 0 as 1 and a negative precision as six,
// and this file asks the caller to say what it means.
I64 FmtF64G(U8 *buf, F64 v, I64 precision)
{
  U8 digits[BIG_LIMBS * 10 + 4];
  U64 mant;
  I64 e2;
  I64 neg;
  I64 x;
  I64 at;
  I64 i;
  I64 n;
  if (precision < 1)
    precision = 1;
  if (precision > 17)
    precision = 17;
  FmtUnpack(v, &mant, &e2, &neg);
  at = 0;
  if (neg) {
    buf[at] = '-';
    at = at + 1;
  }
  if (mant == 0) {
    buf[at] = '0';
    at = at + 1;
    buf[at] = 0;
    return at;
  }
  FmtSigDigits(mant, e2, precision, digits, &x);
  // Trailing zeros are not significant digits: printf drops them, and drops the point with
  // them when nothing is left after it.
  n = precision;
  while (n > 1 && digits[n - 1] == '0')
    n = n - 1;
  if (x < 0 - 4 || x >= precision) {
    buf[at] = digits[0];
    at = at + 1;
    if (n > 1) {
      buf[at] = '.';
      at = at + 1;
      i = 1;
      while (i < n) {
        buf[at] = digits[i];
        at = at + 1;
        i = i + 1;
      }
    }
    buf[at] = 'e';
    at = at + 1;
    if (x < 0) {
      buf[at] = '-';
      at = at + 1;
      x = 0 - x;
    } else {
      buf[at] = '+';
      at = at + 1;
    }
    at = at + FmtI64Pad(buf + at, x, 10, 2);
    return at;
  }
  if (x >= 0) {
    i = 0;
    while (i <= x) {
      if (i < n) {
        buf[at] = digits[i];
      } else {
        buf[at] = '0';
      }
      at = at + 1;
      i = i + 1;
    }
    if (n > x + 1) {
      buf[at] = '.';
      at = at + 1;
      i = x + 1;
      while (i < n) {
        buf[at] = digits[i];
        at = at + 1;
        i = i + 1;
      }
    }
  } else {
    buf[at] = '0';
    at = at + 1;
    buf[at] = '.';
    at = at + 1;
    i = 0;
    while (i < (0 - x) - 1) {
      buf[at] = '0';
      at = at + 1;
      i = i + 1;
    }
    i = 0;
    while (i < n) {
      buf[at] = digits[i];
      at = at + 1;
      i = i + 1;
    }
  }
  buf[at] = 0;
  return at;
}

// Does the decimal `digits` (p of them) times 10^(x-p+1) read back as `mant * 2^e2`? That is
// the round-trip test a shortest writer needs, and it is exact: both sides are scaled to whole
// numbers in a Big and compared, so there is no epsilon to choose.
//
// The decimal is D = dig * 10^(p-1-x) and the value is v = mant * 2^e2. Multiplying through by
// 10^(x-p+1) and by 2^max(0,-e2) turns the comparison into integers; the distance the decimal
// may be from the value is half the gap to the next double, and a power of two has half that
// gap below it.
I64 FmtRoundTrips(U64 mant, I64 e2, U8 *digits, I64 p, I64 x)
{
  Big dig;
  Big a;
  Big b;
  Big lim;
  Big t;
  Big ten;
  I64 s;
  I64 kk;
  I64 kp;
  I64 i;
  s = x - p + 1;
  kk = 0;
  if (s < 0)
    kk = 0 - s;
  kp = 0;
  if (s > 0)
    kp = s;
  BigFromStr(&dig, digits);
  BigSetI64(&ten, 10);
  // A = dig * 10^kp * 2^max(0,-e2), B = mant * 10^kk * 2^max(0,e2), and the bound is half the
  // gap to the next double in the same units.
  a = dig;
  b = dig;
  BigSetU64(&b, mant);
  i = 0;
  while (i < kp) {
    BigMul(&a, &a, &ten);
    i = i + 1;
  }
  i = 0;
  while (i < kk) {
    BigMul(&b, &b, &ten);
    i = i + 1;
  }
  if (e2 < 0)
    BigShl(&a, 0 - e2);
  else if (e2 > 0)
    BigShl(&b, e2);
  if (BigCmp(&a, &b) >= 0) {
    BigSub(&t, &a, &b);
  } else {
    BigSub(&t, &b, &a);
  }
  BigSetI64(&lim, 1);
  i = 0;
  while (i < kk) {
    BigMul(&lim, &lim, &ten);
    i = i + 1;
  }
  if (e2 > 0)
    BigShl(&lim, e2);
  // A power of two has half the gap below it, so a decimal under it has to be closer.
  if (mant == 4503599627370496 && BigCmp(&a, &b) < 0) {
    if (lim.w[0] % 2 == 0) {
      lim.w[0] = lim.w[0] / 2;
    } else {
      BigShl(&t, 1);
    }
  }
  // 2 * |a - b| < lim, in integers.
  BigShl(&t, 1);
  if (BigCmp(&t, &lim) < 0)
    return 1;
  return 0;
}

// The shortest decimal that reads back as `v`, laid out the way printf's "%g" lays out a
// number: the fewest significant digits that round-trip, trailing zeros gone, and the exponent
// form once the decimal exponent is below -4 or at least 16. Sixteen is where Python's repr
// switches too, and repr is what this is checked against, because it is the shortest round-trip
// form there is a plain oracle for.
I64 FmtF64Shortest(U8 *buf, F64 v)
{
  U8 digits[BIG_LIMBS * 10 + 4];
  U64 mant;
  I64 e2;
  I64 neg;
  I64 x;
  I64 p;
  I64 n;
  I64 at;
  I64 i;
  FmtUnpack(v, &mant, &e2, &neg);
  at = 0;
  if (neg) {
    buf[at] = '-';
    at = at + 1;
  }
  if (mant == 0) {
    buf[at] = '0';
    at = at + 1;
    buf[at] = 0;
    return at;
  }
  p = 1;
  while (p < 17) {
    FmtSigDigits(mant, e2, p, digits, &x);
    if (FmtRoundTrips(mant, e2, digits, p, x))
      break;
    p = p + 1;
  }
  if (p >= 17) {
    p = 17;
    FmtSigDigits(mant, e2, p, digits, &x);
  }
  n = p;
  while (n > 1 && digits[n - 1] == '0')
    n = n - 1;
  digits[n] = 0;
  if (x < 0 - 4 || x >= 16) {
    buf[at] = digits[0];
    at = at + 1;
    if (n > 1) {
      buf[at] = '.';
      at = at + 1;
      i = 1;
      while (i < n) {
        buf[at] = digits[i];
        at = at + 1;
        i = i + 1;
      }
    }
    buf[at] = 'e';
    at = at + 1;
    if (x < 0) {
      buf[at] = '-';
      at = at + 1;
      x = 0 - x;
    } else {
      buf[at] = '+';
      at = at + 1;
    }
    at = at + FmtI64Pad(buf + at, x, 10, 2);
    return at;
  }
  if (x >= 0) {
    i = 0;
    while (i <= x) {
      if (i < n) {
        buf[at] = digits[i];
      } else {
        buf[at] = '0';
      }
      at = at + 1;
      i = i + 1;
    }
    if (n > x + 1) {
      buf[at] = '.';
      at = at + 1;
      i = x + 1;
      while (i < n) {
        buf[at] = digits[i];
        at = at + 1;
        i = i + 1;
      }
    }
  } else {
    buf[at] = '0';
    at = at + 1;
    buf[at] = '.';
    at = at + 1;
    i = 0;
    while (i < (0 - x) - 1) {
      buf[at] = '0';
      at = at + 1;
      i = i + 1;
    }
    i = 0;
    while (i < n) {
      buf[at] = digits[i];
      at = at + 1;
      i = i + 1;
    }
  }
  buf[at] = 0;
  return at;
}

// The nearest double to a decimal string, rounded to even on a tie, the way a reader has to
// round to agree with the writer. `s` may carry a sign, digits, a point and an exponent
// (`-1.5e-7`); anything that is not part of a number ends it, so a caller can stop at a space.
//
// The digits become a Big, and the value is that Big times a power of ten. Placing it on the
// double's grid is a division: the quotient carries the mantissa and the remainder decides the
// rounding, so nothing is approximated on the way in. Values outside the range of a double are
// not handled: this answers the largest or the smallest double it can and does not claim
// infinity or zero.
F64 FmtParseF64(U8 *s, U8 **end)
{
  FmtBits b;
  Big digits;
  Big num;
  Big den;
  Big q;
  Big rem;
  Big two;
  Big t;
  Big num2;
  Big den2;
  U8 text[512];
  U64 mant;
  I64 nd;
  I64 i;
  I64 at;
  I64 exp10;
  I64 neg;
  I64 scale;
  I64 bl;
  I64 e;
  I64 c;
  I64 up;
  BigInit(&digits);
  BigInit(&num);
  BigInit(&den);
  BigInit(&q);
  BigInit(&rem);
  BigSetI64(&two, 2);
  i = 0;
  neg = 0;
  if (s[0] == '-') {
    neg = 1;
    i = 1;
  } else if (s[0] == '+') {
    i = 1;
  }
  nd = 0;
  exp10 = 0;
  // The digits go into a text buffer first: leading zeros and the point have to be dropped
  // before the number is built, and the exponent only counts the digits after the point.
  while (s[i] >= '0' && s[i] <= '9') {
    if (nd < 500)
      text[nd] = s[i];
    nd = nd + 1;
    i = i + 1;
  }
  if (s[i] == '.') {
    i = i + 1;
    while (s[i] >= '0' && s[i] <= '9') {
      if (nd < 500)
        text[nd] = s[i];
      nd = nd + 1;
      exp10 = exp10 - 1;
      i = i + 1;
    }
  }
  if (s[i] == 'e' || s[i] == 'E') {
    i = i + 1;
    at = 0;
    if (s[i] == '-') {
      at = 1;
      i = i + 1;
    } else if (s[i] == '+') {
      i = i + 1;
    }
    scale = 0;
    while (s[i] >= '0' && s[i] <= '9') {
      scale = scale * 10 + (s[i] - '0');
      i = i + 1;
    }
    if (at)
      scale = 0 - scale;
    exp10 = exp10 + scale;
  }
  if (end != NULL)
    *end = s + i;
  if (nd > 500)
    nd = 500;
  text[nd] = 0;
  if (nd == 0) {
    b.u = 0;
    if (neg)
      b.u = (U64)1 << 63;
    return b.f;
  }
  BigFromStr(&digits, text);
  if (BigIsZero(&digits)) {
    b.u = 0;
    if (neg)
      b.u = (U64)1 << 63;
    return b.f;
  }
  BigSetI64(&num, 1);
  BigMul(&num, &num, &digits);
  BigSetI64(&den, 1);
  BigSetI64(&t, 10);
  if (exp10 > 0) {
    i = 0;
    while (i < exp10) {
      BigMul(&num, &num, &t);
      i = i + 1;
    }
  } else {
    i = 0;
    while (i < 0 - exp10) {
      BigMul(&den, &den, &t);
      i = i + 1;
    }
  }
  // The binary exponent, chosen so the quotient comes out 54 bits wide: one bit more than the
  // mantissa holds, which is where the rounding decision lives. The estimate from the bit
  // lengths can be a bit out, so the division is repeated until the width is right - it is two
  // passes at most.
  bl = BigBits(&num) - BigBits(&den);
  e = bl - 54;
  i = 0;
  while (i < 3) {
    BigInit(&num2);
    BigInit(&den2);
    num2 = num;
    den2 = den;
    if (e >= 0)
      BigShl(&den2, e);
    else
      BigShl(&num2, 0 - e);
    BigDivMod(&q, &rem, &num2, &den2);
    if (BigBits(&q) == 54)
      break;
    e = e + (BigBits(&q) - 54);
    i = i + 1;
  }
  // A 54-bit quotient rounds to 53: the bit that falls off is worth one unit where half a unit
  // is the tie, and the remainder says whether it is more than a tie.
  up = 0;
  if (BigBit(&q, 0)) {
    if (!BigIsZero(&rem))
      up = 1;
    else if (((q.w[0] >> 1) & 1) != 0)
      up = 1;
  }
  BigShr(&q, 1, &t);
  e = e + 1;
  if (up) {
    BigSetI64(&t, 1);
    BigAdd(&q, &q, &t);
    if (BigBits(&q) > 53) {
      BigShr(&q, 1, &t);
      e = e + 1;
    }
  }
  mant = (U64)q.w[0] | ((U64)q.w[1] << 32);
  // The mantissa is 53 bits with the leading one implicit, and the exponent field counts from
  // -1074 as zero. Below that the value is subnormal: the field stays zero, the implicit one is
  // gone, and the whole mantissa is what is left, so the division is done again in units of the
  // smallest subnormal - the numerator shifted instead of the denominator, because the
  // denominator of a tiny decimal is already as wide as the record holds.
  scale = e + 1075;
  if (scale < 1) {
    num2 = num;
    BigShl(&num2, 1074);
    BigDivMod(&q, &rem, &num2, &den);
    BigShl(&rem, 1);
    c = BigCmpMag(&rem, &den);
    up = 0;
    if (c > 0)
      up = 1;
    else if (c == 0 && (q.w[0] & 1) != 0)
      up = 1;
    if (up) {
      BigSetI64(&t, 1);
      BigAdd(&q, &q, &t);
    }
    mant = (U64)q.w[0] | ((U64)q.w[1] << 32);
    b.u = mant;
    if (neg)
      b.u = b.u | ((U64)1 << 63);
    return b.f;
  }
  if (scale > 2046)
    scale = 2046;
  b.u = ((U64)scale << 52) | (mant & 4503599627370495);
  if (neg)
    b.u = b.u | ((U64)1 << 63);
  return b.f;
}

#endif
