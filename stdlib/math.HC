// math.HC - the integer helpers every other file would otherwise repeat.
//
// Everything here is integer arithmetic on I64, so the answers are exact and the same
// on every target: no floating point, no library, no rounding mode to disagree about.
#ifndef HC_MATH_HC
#define HC_MATH_HC

I64 MathAbs(I64 v)
{
  if (v < 0)
    return -v;
  return v;
}

I64 MathMin(I64 a, I64 b)
{
  if (a < b)
    return a;
  return b;
}

I64 MathMax(I64 a, I64 b)
{
  if (a > b)
    return a;
  return b;
}

// `v` held between `lo` and `hi`. A `lo` above `hi` answers `lo`.
I64 MathClamp(I64 v, I64 lo, I64 hi)
{
  if (v < lo)
    return lo;
  if (v > hi)
    return hi;
  return v;
}

I64 MathSign(I64 v)
{
  if (v < 0)
    return -1;
  if (v > 0)
    return 1;
  return 0;
}

// Euclid, on absolute values, so the answer is never negative.
I64 MathGcd(I64 a, I64 b)
{
  I64 t;
  a = MathAbs(a);
  b = MathAbs(b);
  while (b) {
    t = a % b;
    a = b;
    b = t;
  }
  return a;
}

// `base` to `exp`, by squaring. A negative exponent is 0, and the product wraps the way
// every other I64 multiply in the language wraps.
I64 MathPow(I64 base, I64 exp)
{
  I64 result;
  if (exp < 0)
    return 0;
  result = 1;
  while (exp) {
    if (exp % 2)
      result = result * base;
    base = base * base;
    exp = exp / 2;
  }
  return result;
}

// The largest n with n*n <= v, by Newton's step on integers. Negative input answers 0.
I64 MathIsqrt(I64 v)
{
  I64 x;
  I64 next;
  if (v < 1)
    return 0;
  x = v;
  next = (x + 1) / 2;
  while (next < x) {
    x = next;
    next = (x + v / x) / 2;
  }
  return x;
}

// Sum of an array, so callers do not each write the loop.
I64 MathSum(I64 *a, I64 n)
{
  I64 i;
  I64 sum;
  sum = 0;
  for (i = 0; i < n; i++)
    sum = sum + a[i];
  return sum;
}

#endif
