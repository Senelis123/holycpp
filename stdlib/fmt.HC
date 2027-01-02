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

// A F64 with `places` digits after the point, rounded the way printf rounds: to the nearest
// value, and to the even digit on an exact half (2.5 at no places is "2", 3.5 is "4").
//
// The digits are exact, not the double's idea of them. A double is `mantissa * 2^exponent`,
// so `mantissa * 10^places` divided by `2^-exponent` is the scaled value with nothing lost,
// and the remainder of that division is the tie-breaker. Rounding from the double's own
// arithmetic instead loses the difference exactly where it matters: 0.05 is a double just
// above the half, and a writer that multiplies by ten answers 0.0 where printf answers 0.1.
//
// The value has to fit: `value * 10^places` must stay inside the 512 bits of a Big, which
// covers any number a person writes and the whole part of any double up to about 1e130.
I64 FmtF64(U8 *buf, F64 v, I64 places)
{
  FmtBits b;
  Big m;
  Big rem;
  Big half;
  Big ten;
  Big one;
  U8 digits[BIG_LIMBS * 10 + 4];
  U64 mant;
  U64 u;
  I64 exp;
  I64 e2;
  I64 len;
  I64 at;
  I64 i;
  I64 neg;
  I64 c;
  if (places < 0)
    places = 0;
  if (places > 20)
    places = 20;
  b.f = v;
  u = b.u;
  neg = 0;
  if ((u >> 63) != 0)
    neg = 1;
  exp = (I64)((u >> 52) & 2047);
  mant = u & 4503599627370495;
  if (exp == 0) {
    e2 = 0 - 1074;
  } else {
    mant = mant | 4503599627370496;
    e2 = exp - 1075;
  }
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
// digits, then `e`, a sign and at least two exponent digits. The digits come from the same
// exact division as FmtF64 - the value times a power of ten, divided by 2^-exponent - so the
// rounding is printf's and not the double's.
//
// The scale is not fixed: a tiny value needs more places than a large one before its leading
// digit appears, so the scaling is repeated until the quotient has the digits to print. That,
// and 2048 bits of Big, covers the whole range of a double.
I64 FmtF64Exp(U8 *buf, F64 v, I64 places)
{
  FmtBits b;
  Big m;
  Big rem;
  Big pow;
  Big ten;
  Big one;
  U8 digits[BIG_LIMBS * 10 + 4];
  U64 mant;
  U64 u;
  U64 wide;
  I64 bits;
  I64 exp;
  I64 e2;
  I64 scale;
  I64 len;
  I64 at;
  I64 i;
  I64 neg;
  I64 x;
  I64 c;
  I64 up;
  if (places < 0)
    places = 0;
  if (places > 20)
    places = 20;
  b.f = v;
  u = b.u;
  neg = 0;
  if ((u >> 63) != 0)
    neg = 1;
  exp = (I64)((u >> 52) & 2047);
  mant = u & 4503599627370495;
  if (exp == 0) {
    e2 = 0 - 1074;
  } else {
    mant = mant | 4503599627370496;
    e2 = exp - 1075;
  }
  // Zero has no exponent to write: printf answers 0.000e+00.
  if (mant == 0) {
    at = 0;
    if (neg) {
      buf[at] = '-';
      at = at + 1;
    }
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
    buf[at] = 'e';
    at = at + 1;
    buf[at] = '+';
    at = at + 1;
    buf[at] = '0';
    at = at + 1;
    buf[at] = '0';
    at = at + 1;
    buf[at] = 0;
    return at;
  }
  // The value is scaled up by 10^scale until the quotient has more digits than the ones
  // printed plus a few to round with, then the digits past the printed ones are exact enough
  // for the rounding at the last printed digit to see the true value. A tiny value needs a
  // bigger scale than a large one, so the scale is chosen by trying, not by a constant.
  // The scale is chosen, not guessed: the value is `mant * 2^e2`, so scaling it by 10^s and
  // dividing by 2^-e2 gives about 10^(log10(mant) + s + 0.30103*e2) digits' worth of quotient.
  // Asking for `places` + 5 digits and solving for s is one multiplication of log10(2), and it
  // works for a subnormal too, where the mantissa has no implicit leading one.
  bits = 1;
  wide = mant;
  while (wide > 1) {
    wide = wide >> 1;
    bits = bits + 1;
  }
  scale = places + 20;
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
    // Truncated, not rounded: the digits past the ones printed are there to decide the last
    // printed digit, and rounding here as well would decide it twice. Rounding at this scale
    // is what turned 9.995 into 10.00 - the truncated digits are 9994999..., which rounds down
    // to 9.99 the way printf does.
    BigInit(&rem);
    if (e2 >= 0)
      BigShl(&m, e2);
    else
      BigShr(&m, 0 - e2, &rem);
    len = BigToStr(digits, &m);
    if (len > places + 2)
      break;
    scale = scale + (places + 3 - len) + 2;
    i = i + 1;
  }
  // The value is digits * 10^-scale, so the leading digit weighs 10^(len-1-scale).
  x = (len - 1) - scale;
  // Round the digit string to `places` + 1 digits, the way printf rounds the last one.
  up = 0;
  if (len > places + 1) {
    if (digits[places + 1] > '5') {
      up = 1;
    } else if (digits[places + 1] == '5') {
      up = 0;
      i = places + 2;
      while (i < len) {
        if (digits[i] != '0')
          up = 1;
        i = i + 1;
      }
      if (up == 0 && ((digits[places] - '0') % 2) != 0)
        up = 1;
    }
    if (up) {
      i = places;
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
        x = x + 1;
      }
    }
  } else {
    while (len < places + 1) {
      digits[len] = '0';
      len = len + 1;
    }
    digits[len] = 0;
  }
  at = 0;
  if (neg) {
    buf[at] = '-';
    at = at + 1;
  }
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

#endif
