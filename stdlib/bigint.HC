// bigint.HC - whole numbers wider than a register, in HolyC++.
//
// A Big is a sign and a row of U32 limbs, least significant first, with a count of how many
// are in use, so a number is one fixed-size record and nothing allocates. The width is 64
// limbs, 2048 bits, about 616 decimal digits: enough for the whole range of a double written
// out with twenty places after the point, which is what this file is for. Addition, subtraction, multiplication, comparison, and
// decimal text in both directions.
#ifndef HC_BIGINT_HC
#define HC_BIGINT_HC
#include "str.HC"

#define BIG_LIMBS 64
#define BIG_BASE 4294967296.0

class Big
{
  U32 w[BIG_LIMBS];
  I64 n;
  I64 neg;
};

U0 BigInit(Big *a)
{
  I64 i;
  i = 0;
  while (i < BIG_LIMBS) {
    a->w[i] = 0;
    i = i + 1;
  }
  a->n = 0;
  a->neg = 0;
}

// How many limbs are actually in use, by dropping the zero limbs at the top.
U0 BigTrim(Big *a)
{
  while (a->n > 0 && a->w[a->n - 1] == 0)
    a->n = a->n - 1;
  if (a->n == 0)
    a->neg = 0;
}

// The magnitude of an I64, as a U64, without overflowing on the smallest one.
U64 BigMagnitude(I64 v)
{
  U64 u;
  u = (U64)v;
  if (v < 0)
    u = 0 - u;
  return u;
}

U0 BigSetU64(Big *a, U64 v)
{
  BigInit(a);
  while (v != 0) {
    a->w[a->n] = (U32)(v & 4294967295);
    a->n = a->n + 1;
    v = v >> 32;
  }
}

U0 BigSetI64(Big *a, I64 v)
{
  BigSetU64(a, BigMagnitude(v));
  if (v < 0)
    a->neg = 1;
}

I64 BigIsZero(Big *a)
{
  if (a->n == 0)
    return 1;
  return 0;
}

// -1, 0 or 1, comparing magnitudes only.
I64 BigCmpMag(Big *a, Big *b)
{
  I64 i;
  if (a->n != b->n) {
    if (a->n < b->n)
      return -1;
    return 1;
  }
  i = a->n - 1;
  while (i >= 0) {
    if (a->w[i] != b->w[i]) {
      if (a->w[i] < b->w[i])
        return -1;
      return 1;
    }
    i = i - 1;
  }
  return 0;
}

// -1, 0 or 1 over the signed values.
I64 BigCmp(Big *a, Big *b)
{
  I64 c;
  if (a->neg != b->neg) {
    if (a->neg)
      return -1;
    return 1;
  }
  c = BigCmpMag(a, b);
  if (a->neg)
    return 0 - c;
  return c;
}

// r = a + b, magnitudes only. `r` may be the same record as `a` or `b`.
U0 BigAddMag(Big *r, Big *a, Big *b)
{
  U32 sum[BIG_LIMBS];
  U64 carry;
  U64 t;
  I64 i;
  I64 wide;
  wide = a->n;
  if (b->n > wide)
    wide = b->n;
  carry = 0;
  i = 0;
  while (i < wide) {
    t = carry;
    if (i < a->n)
      t = t + (U64)a->w[i];
    if (i < b->n)
      t = t + (U64)b->w[i];
    sum[i] = (U32)(t & 4294967295);
    carry = t >> 32;
    i = i + 1;
  }
  if (carry != 0 && wide < BIG_LIMBS) {
    sum[wide] = (U32)carry;
    wide = wide + 1;
  }
  i = 0;
  while (i < wide) {
    r->w[i] = sum[i];
    i = i + 1;
  }
  r->n = wide;
  r->neg = 0;
  BigTrim(r);
}

// r = a - b, magnitudes only, and a must be at least b.
U0 BigSubMag(Big *r, Big *a, Big *b)
{
  U32 diff[BIG_LIMBS];
  I64 borrow;
  I64 t;
  I64 i;
  borrow = 0;
  i = 0;
  while (i < a->n) {
    t = (I64)a->w[i] - borrow;
    if (i < b->n)
      t = t - (I64)b->w[i];
    borrow = 0;
    if (t < 0) {
      t = t + 4294967296;
      borrow = 1;
    }
    diff[i] = (U32)t;
    i = i + 1;
  }
  i = 0;
  while (i < a->n) {
    r->w[i] = diff[i];
    i = i + 1;
  }
  r->n = a->n;
  r->neg = 0;
  BigTrim(r);
}

U0 BigAdd(Big *r, Big *a, Big *b)
{
  Big ta;
  Big tb;
  I64 c;
  ta = *a;
  tb = *b;
  if (ta.neg == tb.neg) {
    BigAddMag(r, &ta, &tb);
    r->neg = ta.neg;
    if (BigIsZero(r))
      r->neg = 0;
    return;
  }
  c = BigCmpMag(&ta, &tb);
  if (c == 0) {
    BigInit(r);
    return;
  }
  if (c > 0) {
    BigSubMag(r, &ta, &tb);
    r->neg = ta.neg;
  } else {
    BigSubMag(r, &tb, &ta);
    r->neg = tb.neg;
  }
}

U0 BigSub(Big *r, Big *a, Big *b)
{
  Big tb;
  tb = *b;
  if (tb.n == 0)
    tb.neg = 0;
  else
    tb.neg = 1 - tb.neg;
  BigAdd(r, a, &tb);
}

// r = a * b. The school method over limbs, with a U64 holding each partial product and the
// carry, so nothing overflows before it is added in.
U0 BigMul(Big *r, Big *a, Big *b)
{
  U32 prod[BIG_LIMBS];
  U64 acc;
  I64 i;
  I64 j;
  I64 k;
  I64 neg;
  // The sign is read before anything is written: `r` may be `a`, and clearing r->neg first
  // would lose the sign it is asking about.
  neg = a->neg != b->neg;
  i = 0;
  while (i < BIG_LIMBS) {
    prod[i] = 0;
    i = i + 1;
  }
  i = 0;
  while (i < a->n) {
    acc = 0;
    j = 0;
    while (j < b->n && i + j < BIG_LIMBS) {
      k = i + j;
      acc = acc + (U64)a->w[i] * (U64)b->w[j] + (U64)prod[k];
      prod[k] = (U32)(acc & 4294967295);
      acc = acc >> 32;
      j = j + 1;
    }
    k = i + j;
    while (acc != 0 && k < BIG_LIMBS) {
      acc = acc + (U64)prod[k];
      prod[k] = (U32)(acc & 4294967295);
      acc = acc >> 32;
      k = k + 1;
    }
    i = i + 1;
  }
  i = 0;
  while (i < BIG_LIMBS) {
    r->w[i] = prod[i];
    i = i + 1;
  }
  r->n = BIG_LIMBS;
  r->neg = 0;
  BigTrim(r);
  if (neg && !BigIsZero(r))
    r->neg = 1;
}

// Divide the magnitude by a small number and answer the remainder. In place.
I64 BigDivSmall(Big *a, I64 d)
{
  U64 rem;
  U64 cur;
  I64 i;
  rem = 0;
  i = a->n - 1;
  while (i >= 0) {
    cur = (rem << 32) | (U64)a->w[i];
    a->w[i] = (U32)(cur / (U64)d);
    rem = cur % (U64)d;
    i = i - 1;
  }
  BigTrim(a);
  return (I64)rem;
}

// The decimal text of `a`, into a buffer the caller owns. Answers the number of bytes.
I64 BigToStr(U8 *buf, Big *a)
{
  U8 tmp[BIG_LIMBS * 10 + 4];
  Big t;
  I64 n;
  I64 at;
  I64 r;
  t = *a;
  t.neg = 0;
  n = 0;
  if (BigIsZero(&t)) {
    tmp[0] = '0';
    n = 1;
  }
  while (!BigIsZero(&t)) {
    r = BigDivSmall(&t, 10);
    tmp[n] = (U8)('0' + r);
    n = n + 1;
  }
  at = 0;
  if (a->neg) {
    buf[0] = '-';
    at = 1;
  }
  while (n > 0) {
    buf[at] = tmp[n - 1];
    at = at + 1;
    n = n - 1;
  }
  buf[at] = 0;
  return at;
}

// The value of a decimal string, with an optional leading minus. Anything that is not a
// digit ends the number, so a caller can stop at a space.
U0 BigFromStr(Big *a, U8 *s)
{
  I64 i;
  I64 d;
  I64 sign;
  Big ten;
  Big digit;
  BigInit(a);
  // The sign is kept aside until the digits are in: the value starts at zero, and zero has
  // no sign to carry through the multiply that builds it.
  sign = 0;
  i = 0;
  if (s[0] == '-') {
    sign = 1;
    i = 1;
  }
  BigSetI64(&ten, 10);
  while (s[i] >= '0' && s[i] <= '9') {
    d = s[i] - '0';
    BigMul(a, a, &ten);
    BigSetI64(&digit, d);
    BigAdd(a, a, &digit);
    i = i + 1;
  }
  BigTrim(a);
  if (sign && !BigIsZero(a))
    a->neg = 1;
}

// a = a * 2^bits, in place. The limbs above the width are dropped.
U0 BigShl(Big *a, I64 bits)
{
  U32 out[BIG_LIMBS];
  I64 limbs;
  I64 rem;
  I64 i;
  limbs = bits / 32;
  rem = bits % 32;
  i = 0;
  while (i < BIG_LIMBS) {
    out[i] = 0;
    i = i + 1;
  }
  i = 0;
  while (i < a->n) {
    if (i + limbs < BIG_LIMBS) {
      out[i + limbs] = out[i + limbs] | (U32)((U64)a->w[i] << rem);
      if (rem != 0 && i + limbs + 1 < BIG_LIMBS)
        out[i + limbs + 1] = out[i + limbs + 1] | (U32)((U64)a->w[i] >> (32 - rem));
    }
    i = i + 1;
  }
  i = 0;
  while (i < BIG_LIMBS) {
    a->w[i] = out[i];
    i = i + 1;
  }
  a->n = a->n + limbs + 1;
  if (a->n > BIG_LIMBS)
    a->n = BIG_LIMBS;
  BigTrim(a);
}

// a = a / 2^bits, answering the bits that fell off as `rem`.
U0 BigShr(Big *a, I64 bits, Big *rem)
{
  U32 out[BIG_LIMBS];
  I64 limbs;
  I64 rbits;
  I64 i;
  limbs = bits / 32;
  rbits = bits % 32;
  BigInit(rem);
  i = 0;
  while (i < limbs && i < a->n) {
    rem->w[i] = a->w[i];
    i = i + 1;
  }
  rem->n = i;
  if (rbits != 0 && limbs < a->n) {
    rem->w[limbs] = a->w[limbs] & (U32)(((U64)1 << rbits) - 1);
    rem->n = limbs + 1;
  }
  BigTrim(rem);
  i = 0;
  while (i < BIG_LIMBS) {
    out[i] = 0;
    i = i + 1;
  }
  i = limbs;
  while (i < a->n) {
    out[i - limbs] = a->w[i] >> rbits;
    if (rbits != 0 && i + 1 < a->n)
      out[i - limbs] = out[i - limbs] | (U32)((U64)a->w[i + 1] << (32 - rbits));
    i = i + 1;
  }
  i = 0;
  while (i < BIG_LIMBS) {
    a->w[i] = out[i];
    i = i + 1;
  }
  a->n = a->n - limbs;
  if (a->n < 0)
    a->n = 0;
  BigTrim(a);
}

// a = 2^bits.
U0 BigSetPow2(Big *a, I64 bits)
{
  BigInit(a);
  if (bits < 0 || bits >= BIG_LIMBS * 32)
    return;
  a->w[bits / 32] = (U32)((U64)1 << (bits % 32));
  a->n = bits / 32 + 1;
}

// How many significant bits `a` has. Zero has none.
I64 BigBits(Big *a)
{
  U32 w;
  I64 n;
  if (a->n == 0)
    return 0;
  w = a->w[a->n - 1];
  n = (a->n - 1) * 32;
  while (w != 0) {
    w = w >> 1;
    n = n + 1;
  }
  return n;
}

I64 BigBit(Big *a, I64 i)
{
  if (i < 0 || i >= BIG_LIMBS * 32)
    return 0;
  if ((a->w[i / 32] >> (i % 32)) & 1)
    return 1;
  return 0;
}

U0 BigSetBit(Big *a, I64 i)
{
  if (i < 0 || i >= BIG_LIMBS * 32)
    return;
  a->w[i / 32] = a->w[i / 32] | (U32)((U64)1 << (i % 32));
  if (i / 32 + 1 > a->n)
    a->n = i / 32 + 1;
}

// q = a / b and r = a % b, both magnitudes only, the way C divides: the quotient is truncated
// towards zero and the remainder takes the sign of the dividend. School long division over
// bits, which is slower than the limb-by-limb method and much easier to be sure of.
U0 BigDivMod(Big *q, Big *r, Big *a, Big *b)
{
  Big ta;
  Big tb;
  Big rem;
  Big qq;
  I64 i;
  I64 bits;
  I64 negq;
  BigInit(q);
  BigInit(r);
  if (BigIsZero(b))
    return;
  ta = *a;
  tb = *b;
  ta.neg = 0;
  tb.neg = 0;
  negq = a->neg != b->neg;
  BigInit(&rem);
  BigInit(&qq);
  bits = BigBits(&ta);
  i = bits - 1;
  while (i >= 0) {
    BigShl(&rem, 1);
    if (BigBit(&ta, i))
      BigSetBit(&rem, 0);
    if (BigCmpMag(&rem, &tb) >= 0) {
      BigSubMag(&rem, &rem, &tb);
      BigSetBit(&qq, i);
    }
    i = i - 1;
  }
  *q = qq;
  *r = rem;
  if (negq && !BigIsZero(q))
    q->neg = 1;
  if (a->neg && !BigIsZero(r))
    r->neg = 1;
}

#endif
